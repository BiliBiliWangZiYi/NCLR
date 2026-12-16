//! A single export owns these values. Workers attach only for the duration of a job.
use crate::{block::Block, shape_final::Evaluated, states::StateTable};
use std::{
    cell::RefCell,
    path::{Path, PathBuf},
    sync::{Arc, OnceLock},
};

type Slot<T> = OnceLock<Result<Arc<T>, String>>;

#[derive(Default)]
pub struct Session {
    jar: PathBuf,
    pub(crate) files: Slot<crate::JarFiles>,
    item_ids: Slot<Vec<String>>,
    components: Slot<std::collections::BTreeMap<String, serde_json::Value>>,
    registries: Slot<serde_json::Value>,
    flags: Slot<Vec<bool>>,
    pub(crate) registry: Slot<Vec<Block>>,
    pub(crate) state_table: Slot<StateTable>,
    pub(crate) properties: Slot<crate::shape::Tables>,
    pub(crate) evaluate: Slot<Evaluated>,
}

thread_local! {
    static ACTIVE: RefCell<Option<Arc<Session>>> = const { RefCell::new(None) };
}

impl Session {
    pub fn flags(
        jar: &Path,
        build: impl FnOnce() -> Result<Vec<bool>, String>,
    ) -> Result<Arc<Vec<bool>>, String> {
        cached(jar, |s| &s.flags, build)
    }

    pub fn registries(
        jar: &Path,
        build: impl FnOnce() -> Result<serde_json::Value, String>,
    ) -> Result<Arc<serde_json::Value>, String> {
        cached(jar, |s| &s.registries, build)
    }

    pub fn components(
        jar: &Path,
        build: impl FnOnce() -> Result<std::collections::BTreeMap<String, serde_json::Value>, String>,
    ) -> Result<Arc<std::collections::BTreeMap<String, serde_json::Value>>, String> {
        cached(jar, |s| &s.components, build)
    }

    pub fn item_ids(
        jar: &Path,
        build: impl FnOnce() -> Result<Vec<String>, String>,
    ) -> Result<Arc<Vec<String>>, String> {
        cached(jar, |s| &s.item_ids, build)
    }

    pub fn new(jar: &Path) -> Arc<Self> {
        Arc::new(Self {
            jar: jar.to_owned(),
            ..Self::default()
        })
    }

    pub fn enter<R>(self: &Arc<Self>, run: impl FnOnce() -> R) -> R {
        struct Restore(Option<Arc<Session>>);
        impl Drop for Restore {
            fn drop(&mut self) {
                ACTIVE.replace(self.0.take());
            }
        }
        let _restore = Restore(ACTIVE.replace(Some(self.clone())));
        run()
    }

    pub fn finish(mut self: Arc<Self>, out: &Path) -> Result<(), String> {
        let session = Arc::get_mut(&mut self).ok_or("export workers still active")?;
        let shapes = session.evaluate.take().ok_or("no shape evaluation")??;
        let mut shapes = Arc::try_unwrap(shapes).map_err(|_| "shapes still in use")?;
        self.enter(|| {
            crate::shape_scaffold::refine(&self.jar, &mut shapes)?;
            crate::shape_final::write_bundle(&shapes, out)
        })
    }
}

pub(crate) fn cached<T>(
    jar: &Path,
    slot: impl FnOnce(&Session) -> &Slot<T>,
    build: impl FnOnce() -> Result<T, String>,
) -> Result<Arc<T>, String> {
    let active = ACTIVE.with(|cell| cell.borrow().clone());
    let create = || build().map(Arc::new);
    match active {
        Some(s) if s.jar == jar => slot(&s).get_or_init(create).clone(),
        _ => create(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    #[test]
    fn concurrent_jobs_share_one_initialization_but_not_other_jars() {
        let path = Path::new("client.jar");
        let session = Session::new(path);
        let calls = AtomicUsize::new(0);
        std::thread::scope(|scope| {
            for _ in 0..4 {
                scope.spawn(|| {
                    session.enter(|| {
                        let flags = Session::flags(path, || {
                            calls.fetch_add(1, Ordering::Relaxed);
                            Ok(vec![true])
                        })
                        .unwrap();
                        assert_eq!(flags.as_slice(), &[true]);
                    })
                });
            }
        });
        assert_eq!(calls.load(Ordering::Relaxed), 1);
        session.enter(|| {
            assert!(Session::flags(Path::new("other.jar"), || Ok(vec![]))
                .unwrap()
                .is_empty());
            Session::new(path).enter(|| {
                assert!(Session::flags(path, || Err("bad jar".into())).is_err());
            });
            assert!(Session::flags(path, || unreachable!()).unwrap()[0]);
        });
        assert!(Session::flags(path, || Ok(vec![])).unwrap().is_empty());
    }

    #[test]
    fn failed_build_is_local_to_this_attempt() {
        let jar = Path::new("client.jar");
        Session::new(jar).enter(|| {
            assert!(Session::item_ids(jar, || Err("read error".into())).is_err());
            assert!(Session::item_ids(jar, || unreachable!()).is_err());
        });
        Session::new(jar).enter(|| {
            assert!(Session::item_ids(jar, || Ok(vec![])).is_ok());
        });
    }
}
