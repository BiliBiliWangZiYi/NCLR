//! 固定大小后台线程池：
//! - 所有网络请求、JSON 解析、配置读写、后续音频解码均在本池或专用后台线程运行；
//! - `submit` 使用 `try_send` 非阻塞投递，队列满时立即返回 `Err(Error::QueueFull)`；
//! - 每个任务带独立 `CancelToken`，并隔离 panic（单个任务 panic 不会杀死工作线程）；
//! - `Drop` / `shutdown` 只置原子标志并断开队列，**绝不 `join()` 阻塞主线程**，线程自行退出。

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, SyncSender, TrySendError};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;
use std::time::Duration;

use crate::bus::{CancelToken, InboxSender};
use crate::error::{Error, Result};

type Job<E> = Box<dyn FnOnce(JobContext<E>) -> Result<()> + Send + 'static>;

struct JobEnvelope<E> {
    job: Job<E>,
    cancel: CancelToken,
}

struct PoolShared<E> {
    tx: Mutex<Option<SyncSender<JobEnvelope<E>>>>,
    shutdown: AtomicBool,
    submitted: AtomicU64,
    completed: AtomicU64,
    failed: AtomicU64,
    panicked: AtomicU64,
    started_workers: AtomicU64,
}

/// 传给后台任务上下文对象的句柄：非阻塞回传主线程消息 + 查询取消令牌。
pub struct JobContext<E> {
    cancel: CancelToken,
    out: InboxSender<E>,
}

impl<E> JobContext<E> {
    pub fn emit(&self, event: E) -> bool {
        self.out.try_post(event)
    }

    pub fn cancel_token(&self) -> CancelToken {
        self.cancel.clone()
    }

    pub fn ensure_running(&self) -> Result<()> {
        self.cancel_token().check()
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PoolStats {
    pub submitted: u64,
    pub completed: u64,
    pub failed: u64,
    pub panicked: u64,
    pub started_workers: u64,
}

pub struct WorkerPool<E: Send + 'static> {
    shared: Arc<PoolShared<E>>,
}

impl<E: Send + 'static> Clone for WorkerPool<E> {
    fn clone(&self) -> Self {
        Self {
            shared: Arc::clone(&self.shared),
        }
    }
}

impl<E: Send + 'static> WorkerPool<E> {
    /// 降级池：当操作系统无法创建任何工作线程时使用，所有 `submit` 干净返回错误而不 panic。
    pub fn disabled() -> Self {
        Self {
            shared: Arc::new(PoolShared {
                tx: Mutex::new(None),
                shutdown: AtomicBool::new(true),
                submitted: AtomicU64::new(0),
                completed: AtomicU64::new(0),
                failed: AtomicU64::new(0),
                panicked: AtomicU64::new(0),
                started_workers: AtomicU64::new(0),
            }),
        }
    }

    pub fn new(
        name_prefix: &str,
        worker_count: usize,
        queue_capacity: usize,
        out: InboxSender<E>,
    ) -> Result<Self> {
        let count = worker_count.clamp(1, 32);
        let (tx, rx) = mpsc::sync_channel::<JobEnvelope<E>>(queue_capacity.max(1));
        let shared = Arc::new(PoolShared {
            tx: Mutex::new(Some(tx)),
            shutdown: AtomicBool::new(false),
            submitted: AtomicU64::new(0),
            completed: AtomicU64::new(0),
            failed: AtomicU64::new(0),
            panicked: AtomicU64::new(0),
            started_workers: AtomicU64::new(0),
        });

        let rx = Arc::new(Mutex::new(rx));
        for idx in 0..count {
            let shared_clone = Arc::clone(&shared);
            let rx_clone = Arc::clone(&rx);
            let out_clone = out.clone();
            let thread_name = format!("{name_prefix}-{idx}");
            let builder = thread::Builder::new().name(thread_name);
            builder
                .spawn(move || worker_loop(shared_clone, rx_clone, out_clone))
                .map_err(Error::Io)?;
            shared.started_workers.fetch_add(1, Ordering::Relaxed);
        }

        Ok(Self { shared })
    }

    /// 非阻塞提交后台任务。返回可用于取消该任务的 `CancelToken`。
    pub fn submit<F>(&self, task: F) -> Result<CancelToken>
    where
        F: FnOnce(JobContext<E>) -> Result<()> + Send + 'static,
    {
        if self.shared.shutdown.load(Ordering::Acquire) {
            return Err(Error::PoolShuttingDown);
        }
        let cancel = CancelToken::new();
        let envelope = JobEnvelope {
            cancel: cancel.clone(),
            job: Box::new(task),
        };
        let guard = self.shared.tx.lock().unwrap_or_else(PoisonError::into_inner);
        let tx = guard.as_ref().ok_or(Error::PoolShuttingDown)?;
        match tx.try_send(envelope) {
            Ok(()) => {
                self.shared.submitted.fetch_add(1, Ordering::Relaxed);
                Ok(cancel)
            }
            Err(TrySendError::Full(_)) => Err(Error::QueueFull),
            Err(TrySendError::Disconnected(_)) => Err(Error::ChannelClosed),
        }
    }

    /// 非阻塞关闭：设置关闭标志并丢弃发送端，空闲/超时工作线程在 ≤20ms 内自行退出。
    /// 不 join 任何线程，绝不阻塞调用方（游戏主线程安全）。
    pub fn shutdown(&self) {
        self.shared.shutdown.store(true, Ordering::Release);
        let mut guard = self.shared.tx.lock().unwrap_or_else(PoisonError::into_inner);
        drop(guard.take());
    }

    pub fn is_shutting_down(&self) -> bool {
        self.shared.shutdown.load(Ordering::Acquire)
    }

    pub fn stats(&self) -> PoolStats {
        PoolStats {
            submitted: self.shared.submitted.load(Ordering::Relaxed),
            completed: self.shared.completed.load(Ordering::Relaxed),
            failed: self.shared.failed.load(Ordering::Relaxed),
            panicked: self.shared.panicked.load(Ordering::Relaxed),
            started_workers: self.shared.started_workers.load(Ordering::Relaxed),
        }
    }
}

impl<E: Send + 'static> Drop for WorkerPool<E> {
    fn drop(&mut self) {
        // Arc 内部最后一个句柄释放时才真正关闭；纯原子/锁内指针操作，绝不 join 线程。
        if Arc::strong_count(&self.shared) == 1 {
            self.shutdown();
        }
    }
}

fn worker_loop<E: Send + 'static>(
    shared: Arc<PoolShared<E>>,
    rx: Arc<Mutex<Receiver<JobEnvelope<E>>>>,
    out: InboxSender<E>,
) {
    loop {
        if shared.shutdown.load(Ordering::Acquire) {
            break;
        }
        // 只在 recv_timeout 瞬间持有接收锁，拿到任务后立即释放锁再执行任务，
        // 避免串行化多个 worker 的执行时间。
        let next = {
            let guard = rx.lock().unwrap_or_else(PoisonError::into_inner);
            guard.recv_timeout(Duration::from_millis(20))
        };
        match next {
            Ok(envelope) => {
                let cancel = envelope.cancel.clone();
                let ctx = JobContext { cancel, out: out.clone() };
                let outcome =
                    catch_unwind(AssertUnwindSafe(|| (envelope.job)(ctx)));
                match outcome {
                    Ok(Ok(())) => {
                        shared.completed.fetch_add(1, Ordering::Relaxed);
                    }
                    Ok(Err(err)) => {
                        if !err.is_cancelled() {
                            shared.failed.fetch_add(1, Ordering::Relaxed);
                        } else {
                            shared.completed.fetch_add(1, Ordering::Relaxed);
                        }
                    }
                    Err(_) => {
                        shared.panicked.fetch_add(1, Ordering::Relaxed);
                    }
                }
            }
            Err(RecvTimeoutError::Timeout) => continue,
            Err(RecvTimeoutError::Disconnected) => break,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bus::{bounded_channel, recv_timeout_test_helper};
    use std::time::Instant;

    #[test]
    fn pool_runs_tasks_and_returns_events_to_main_side() {
        let (tx, rx) = bounded_channel::<u32>(64);
        let pool = WorkerPool::new("test-worker", 3, 32, tx).expect("spawn pool");
        for i in 0..20u32 {
            pool.submit(move |ctx| {
                ctx.ensure_running()?;
                if !ctx.emit(i * 2) {
                    return Err(Error::ChannelClosed);
                }
                Ok(())
            })
            .expect("submit");
        }

        let mut sum = 0u32;
        let deadline = Instant::now() + Duration::from_secs(3);
        while sum < 380 && Instant::now() < deadline {
            if let Some(v) = recv_timeout_test_helper(&rx, Duration::from_millis(200)) {
                sum += v;
            }
        }
        assert_eq!(sum, 20 * 19, "20 tasks (0..=19 doubled) must all complete");
        pool.shutdown();
    }

    #[test]
    fn queue_full_never_blocks_caller() {
        let (tx, _rx) = bounded_channel::<u32>(4);
        let pool = WorkerPool::new("test-blocked", 1, 2, tx).expect("spawn pool");
        // 用阻塞门闩占住唯一 worker（在独立测试后台线程里发送放行信号）。
        let (gate_tx, gate_rx) = std::sync::mpsc::channel::<()>();
        pool.submit(move |_ctx| {
            let _ = gate_rx.recv_timeout(Duration::from_secs(2));
            Ok(())
        })
        .expect("first blocking job");
        // 等 worker 取走第一个任务。
        std::thread::sleep(Duration::from_millis(60));

        pool.submit(|_ctx| Ok(())).expect("queued 1");
        pool.submit(|_ctx| Ok(())).expect("queued 2");

        let start = Instant::now();
        let overflow = pool.submit(|_ctx| Ok(()));
        let elapsed = start.elapsed();
        assert!(matches!(overflow, Err(Error::QueueFull)));
        assert!(elapsed < Duration::from_millis(50), "submit must never block");

        let _ = gate_tx.send(());
        pool.shutdown();
    }

    #[test]
    fn panicking_task_does_not_kill_worker_threads() {
        let (tx, rx) = bounded_channel::<&'static str>(8);
        let pool = WorkerPool::new("test-panic", 1, 8, tx).expect("spawn pool");
        pool.submit(|_ctx| -> Result<()> {
            panic!("intentional panic inside worker task");
        })
        .expect("submit panic task");
        pool.submit(|ctx| {
            ctx.emit("alive");
            Ok(())
        })
        .expect("submit healthy task");

        let got = recv_timeout_test_helper(&rx, Duration::from_secs(2));
        assert_eq!(got, Some("alive"));
        assert_eq!(pool.stats().panicked, 1);
        pool.shutdown();
    }

    #[test]
    fn cancel_token_stops_long_loop_and_shutdown_is_non_blocking() {
        let (tx, _rx) = bounded_channel::<u32>(8);
        let pool = WorkerPool::new("test-cancel", 1, 4, tx).expect("spawn pool");
        let token = pool
            .submit(|ctx| {
                loop {
                    ctx.ensure_running()?;
                    std::thread::sleep(Duration::from_millis(5));
                }
            })
            .expect("submit cancellable loop");

        std::thread::sleep(Duration::from_millis(20));
        token.cancel();
        std::thread::sleep(Duration::from_millis(40));
        assert!(pool.stats().completed >= 1);

        let start = Instant::now();
        pool.shutdown();
        assert!(start.elapsed() < Duration::from_millis(20));
        assert!(matches!(
            pool.submit(|_ctx| Ok(())),
            Err(Error::PoolShuttingDown)
        ));
    }
}
