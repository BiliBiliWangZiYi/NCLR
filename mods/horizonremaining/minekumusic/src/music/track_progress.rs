//! 歌单分页加载时的线程局部进度与部分结果回调。
//!
//! 对应上游 `TrackLoadProgress.kt`。上游在 Java `ThreadLocal` 上挂 listener 并在 `try/finally` 移除；
//! 这里用 `thread_local!` + RAII 守卫实现：
//! 1. 仅在调用 `with_track_progress` 的那个后台工作线程内生效，不串扰其他任务；
//! 2. 闭包正常返回或 panic unwind 离开作用域时都会恢复之前的 listener，绝不把工作线程池污染到下一个任务；
//! 3. 单次回调抛 panic（对应上游 listener 抛异常被吞掉）不影响拉歌流程（用 `catch_unwind` 隔离）。
//!
//! 所有回调都在后台工作线程上执行，严禁在回调里操作主线程 UI 对象（需通过 `WorkerEvent` inbox 回传主线程）。

use std::cell::RefCell;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::rc::Rc;

use super::model::Track;

#[derive(Clone)]
pub struct ProgressCallbacks {
    pub on_progress: Rc<dyn Fn(i32, i32)>,
    pub on_partial: Option<Rc<dyn Fn(&[Track])>>,
}

impl ProgressCallbacks {
    pub fn new<F>(on_progress: F) -> Self
    where
        F: Fn(i32, i32) + 'static,
    {
        Self {
            on_progress: Rc::new(on_progress),
            on_partial: None,
        }
    }

    pub fn with_partial<F>(mut self, on_partial: F) -> Self
    where
        F: Fn(&[Track]) + 'static,
    {
        self.on_partial = Some(Rc::new(on_partial));
        self
    }
}

thread_local! {
    static CURRENT_CALLBACKS: RefCell<Option<ProgressCallbacks>> = const { RefCell::new(None) };
}

struct ProgressScopeGuard {
    previous: Option<ProgressCallbacks>,
}

impl Drop for ProgressScopeGuard {
    fn drop(&mut self) {
        CURRENT_CALLBACKS.with(|slot| {
            *slot.borrow_mut() = self.previous.take();
        });
    }
}

/// 在指定线程局部作用域内执行 `body`（对应 Kotlin `TrackLoadProgress.track` 的 try/finally）。
pub fn with_track_progress<R>(callbacks: ProgressCallbacks, body: impl FnOnce() -> R) -> R {
    let previous = CURRENT_CALLBACKS.with(|slot| slot.borrow_mut().replace(callbacks));
    let _guard = ProgressScopeGuard { previous };
    body()
}

pub fn report_load_progress(loaded: i32, total: i32) {
    let cb = CURRENT_CALLBACKS.with(|slot| slot.borrow().as_ref().map(|c| c.on_progress.clone()));
    if let Some(cb) = cb {
        let _ = catch_unwind(AssertUnwindSafe(|| cb(loaded, total)));
    }
}

/// 交付当前已拿到的有序前缀（调用方保证每次都以上一次为前缀只往后追加）。
pub fn report_partial_tracks(tracks: &[Track]) {
    let cb = CURRENT_CALLBACKS.with(|slot| {
        slot.borrow().as_ref().and_then(|c| c.on_partial.clone())
    });
    if let Some(cb) = cb {
        let _ = catch_unwind(AssertUnwindSafe(|| cb(tracks)));
    }
}

pub fn wants_partial() -> bool {
    CURRENT_CALLBACKS.with(|slot| slot.borrow().as_ref().is_some_and(|c| c.on_partial.is_some()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell as StdRefCell;

    #[test]
    fn scoped_progress_restores_after_nested_and_panic_and_is_thread_local() {
        let log = Rc::new(StdRefCell::new(Vec::<String>::new()));
        // outside scope -> nothing happens
        report_load_progress(1, 10);
        assert!(!wants_partial());

        let outer_log = log.clone();
        with_track_progress(
            ProgressCallbacks::new(move |l, t| outer_log.borrow_mut().push(format!("outer {l}/{t}")))
                .with_partial(|_| {}),
            || {
                assert!(wants_partial());
                report_load_progress(1, 10);
                let inner_log = log.clone();
                let result = std::panic::catch_unwind(AssertUnwindSafe(|| {
                    with_track_progress(ProgressCallbacks::new(move |l, t| inner_log.borrow_mut().push(format!("inner {l}/{t}"))), || {
                        assert!(!wants_partial());
                        report_load_progress(2, 5);
                        panic!("simulated worker failure");
                    })
                }));
                assert!(result.is_err());
                // inner guard unwound -> outer restored, partial listener back
                assert!(wants_partial());
                report_load_progress(3, 10);
            },
        );
        // all cleared on worker thread exit of scope
        assert!(!wants_partial());
        report_load_progress(9, 10);

        let logged = log.borrow().clone();
        assert_eq!(logged, vec!["outer 1/10".to_owned(), "inner 2/5".to_owned(), "outer 3/10".to_owned()]);

        // Another thread has an isolated thread-local slot
        std::thread::spawn(|| {
            assert!(!wants_partial());
            report_load_progress(7, 8);
        })
        .join()
        .expect("worker join");
        assert_eq!(log.borrow().len(), 3);
    }

    #[test]
    fn partial_prefix_delivery_and_panicking_listener_isolated() {
        let seen = Rc::new(StdRefCell::new(Vec::<usize>::new()));
        let seen2 = seen.clone();
        with_track_progress(
            ProgressCallbacks::new(|_, _| panic!("listener blew up"))
                .with_partial(move |tracks: &[Track]| seen2.borrow_mut().push(tracks.len())),
            || {
                report_load_progress(1, 4); // panicking callback must be swallowed
                report_partial_tracks(&[]);
                report_partial_tracks(&[]); // len 0 twice as model example
            },
        );
        assert_eq!(seen.borrow().as_slice(), &[0, 0]);
    }
}
