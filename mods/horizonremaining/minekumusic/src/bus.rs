//! 非阻塞有界通信原语：后台线程向主线程投递结果用 `try_send`（队列满绝不阻塞后台线程），
//! 游戏主线程每 tick 用 `drain(limit)` 限量消费（避免一次涌入过多事件造成掉帧）。

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, SyncSender, TryRecvError, TrySendError};
use std::time::Duration;

use crate::error::{Error, Result};

#[derive(Default)]
struct BusStats {
    posted: AtomicU64,
    dropped_full: AtomicU64,
    dropped_disconnected: AtomicU64,
    drained: AtomicU64,
}

/// 通道统计快照（用于界面诊断展示和测试断言）。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct BusStatsSnapshot {
    pub posted: u64,
    pub dropped_full: u64,
    pub dropped_disconnected: u64,
    pub drained: u64,
}

/// 后台侧发送句柄：Clone 成本为 O(1)，所有发送均为非阻塞。
pub struct InboxSender<T> {
    tx: SyncSender<T>,
    stats: Arc<BusStats>,
}

impl<T> Clone for InboxSender<T> {
    fn clone(&self) -> Self {
        Self {
            tx: self.tx.clone(),
            stats: Arc::clone(&self.stats),
        }
    }
}

impl<T> InboxSender<T> {
    /// 非阻塞投递：成功返回 `true`；队列满或接收端关闭时立即返回 `false` 并计入统计。
    pub fn try_post(&self, msg: T) -> bool {
        match self.tx.try_send(msg) {
            Ok(()) => {
                self.stats.posted.fetch_add(1, Ordering::Relaxed);
                true
            }
            Err(TrySendError::Full(_)) => {
                self.stats.dropped_full.fetch_add(1, Ordering::Relaxed);
                false
            }
            Err(TrySendError::Disconnected(_)) => {
                self.stats
                    .dropped_disconnected
                    .fetch_add(1, Ordering::Relaxed);
                false
            }
        }
    }
}

/// 主线程侧接收句柄：只允许在游戏主 Tick 线程调用 `drain`。
pub struct InboxReceiver<T> {
    rx: Receiver<T>,
    stats: Arc<BusStats>,
}

impl<T> InboxReceiver<T> {
    /// 每 tick 最多消费 `max_items` 条消息；非阻塞。返回本次实际消费数量。
    pub fn drain(&self, max_items: usize, mut handler: impl FnMut(T)) -> usize {
        let mut handled = 0usize;
        while handled < max_items {
            match self.rx.try_recv() {
                Ok(msg) => {
                    handler(msg);
                    handled += 1;
                }
                Err(TryRecvError::Empty | TryRecvError::Disconnected) => break,
            }
        }
        if handled > 0 {
            self.stats.drained.fetch_add(handled as u64, Ordering::Relaxed);
        }
        handled
    }

    pub fn snapshot(&self) -> BusStatsSnapshot {
        BusStatsSnapshot {
            posted: self.stats.posted.load(Ordering::Relaxed),
            dropped_full: self.stats.dropped_full.load(Ordering::Relaxed),
            dropped_disconnected: self.stats.dropped_disconnected.load(Ordering::Relaxed),
            drained: self.stats.drained.load(Ordering::Relaxed),
        }
    }
}

pub fn bounded_channel<T>(capacity: usize) -> (InboxSender<T>, InboxReceiver<T>) {
    let (tx, rx) = mpsc::sync_channel(capacity.max(1));
    let stats = Arc::new(BusStats::default());
    (
        InboxSender {
            tx,
            stats: Arc::clone(&stats),
        },
        InboxReceiver { rx, stats },
    )
}

/// 后台任务取消令牌：原子布尔共享，主线程设置后，后台 IO/解码循环在下一个检查点退出。
#[derive(Clone, Debug, Default)]
pub struct CancelToken {
    flag: Arc<AtomicBool>,
}

impl CancelToken {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn cancel(&self) {
        self.flag.store(true, Ordering::Release);
    }

    pub fn is_cancelled(&self) -> bool {
        self.flag.load(Ordering::Acquire)
    }

    pub fn check(&self) -> Result<()> {
        if self.is_cancelled() {
            Err(Error::Cancelled)
        } else {
            Ok(())
        }
    }
}

/// 供测试和后台非 Tick 上下文等待通道消息（绝不用于游戏主 Tick 线程）。
pub fn recv_timeout_test_helper<T>(
    inbox: &InboxReceiver<T>,
    timeout: Duration,
) -> Option<T> {
    // InboxReceiver 只暴露非阻塞 drain；测试线程用轻量休眠轮询直到超时。
    let start = std::time::Instant::now();
    loop {
        let mut found = None;
        inbox.drain(1, |item| {
            found = Some(item);
        });
        if found.is_some() {
            return found;
        }
        if start.elapsed() >= timeout {
            return None;
        }
        std::thread::sleep(Duration::from_millis(2));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bounded_channel_drops_when_full_without_blocking() {
        let (tx, rx) = bounded_channel::<u32>(2);
        assert!(tx.try_post(1));
        assert!(tx.try_post(2));
        // 第三条超出容量：非阻塞丢弃并计数。
        assert!(!tx.try_post(3));

        // 每 tick 限量消费 1 条。
        let mut got = Vec::new();
        assert_eq!(rx.drain(1, |v| got.push(v)), 1);
        assert_eq!(got, vec![1]);
        assert_eq!(rx.drain(10, |v| got.push(v)), 1);
        assert_eq!(got, vec![1, 2]);
        assert_eq!(rx.drain(10, |v| got.push(v)), 0);

        let snap = rx.snapshot();
        assert_eq!(snap.dropped_full, 1);
        assert_eq!(snap.drained, 2);
    }

    #[test]
    fn disconnected_receiver_is_handled_without_panic() {
        let (tx, rx) = bounded_channel::<u32>(4);
        drop(rx);
        assert!(!tx.try_post(99));
    }

    #[test]
    fn cancel_token_signals_cancellation() {
        let token = CancelToken::new();
        assert!(token.check().is_ok());
        let clone = token.clone();
        token.cancel();
        assert!(clone.is_cancelled());
        assert!(matches!(clone.check(), Err(Error::Cancelled)));
    }
}
