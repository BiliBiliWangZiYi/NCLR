// You can get back to a tile before it finishes saving
// Keep the latest copy until the write goes through
use std::{
    collections::HashMap,
    sync::{Arc, Mutex, mpsc},
    thread::{self, JoinHandle},
};

struct Snapshot {
    pixels: Arc<[u8]>,
    failed: bool,
}

type Pending = Arc<Mutex<HashMap<String, Snapshot>>>;

pub struct Writer {
    jobs: mpsc::Sender<String>,
    pending: Pending,
    worker: JoinHandle<()>,
}

fn write_latest(pending: &Pending, path: &str, write: &impl Fn(&str, &[u8]) -> bool) {
    loop {
        let pixels = pending.lock().unwrap()[path].pixels.clone();
        // Drop the lock before checking the quota or writing to disk
        let saved = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| write(path, &pixels)))
            .unwrap_or(false);
        let mut queue = pending.lock().unwrap();
        let current = queue.get_mut(path).unwrap();
        if !Arc::ptr_eq(&pixels, &current.pixels) {
            continue;
        }
        if saved {
            queue.remove(path);
        } else {
            current.failed = true;
        }
        return;
    }
}

impl Writer {
    pub fn start(write: impl Fn(&str, &[u8]) -> bool + Send + 'static) -> std::io::Result<Self> {
        let (jobs, requests) = mpsc::channel::<String>();
        let pending: Pending = Default::default();
        let shared = pending.clone();
        let worker = thread::Builder::new()
            .name("baconutil map saves".into())
            .spawn(move || {
                for path in requests {
                    write_latest(&shared, &path, &write);
                }
            })?;
        Ok(Self {
            jobs,
            pending,
            worker,
        })
    }

    pub fn read(&self, path: &str) -> Option<Vec<u8>> {
        self.pending
            .lock()
            .unwrap()
            .get(path)
            .map(|s| s.pixels.to_vec())
    }

    pub fn enqueue(&self, path: &str, pixels: &[u8]) -> bool {
        let snapshot = Snapshot {
            pixels: Arc::from(pixels),
            failed: false,
        };
        let mut queue = self.pending.lock().unwrap();
        if let Some(old) = queue.insert(path.to_owned(), snapshot)
            && !old.failed
        {
            return !self.worker.is_finished();
        }
        self.jobs.send(path.to_owned()).is_ok()
    }

    pub fn retry_failed(&self) -> bool {
        let mut clean = !self.worker.is_finished();
        for (path, snapshot) in self.pending.lock().unwrap().iter_mut() {
            if snapshot.failed {
                clean = false;
                snapshot.failed = self.jobs.send(path.clone()).is_err();
            }
        }
        clean
    }

    pub fn len(&self) -> usize {
        self.pending.lock().unwrap().len()
    }

    pub fn finish(self, mut retry: impl FnMut(&str, &[u8]) -> bool) {
        drop(self.jobs);
        let _ = self.worker.join();
        for (path, snapshot) in self.pending.lock().unwrap().drain() {
            if !retry(&path, &snapshot.pixels) {
                eprintln!("baconutil could not save map tile {path}");
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stale_completion_cannot_erase_newer_layer_data() {
        let (start, started) = mpsc::channel();
        let (resume, wait) = mpsc::channel();
        let writer = Writer::start(move |_, bytes| {
            start.send(bytes[0]).unwrap();
            if bytes[0] == 1 {
                wait.recv().unwrap();
            }
            true
        })
        .unwrap();
        writer.enqueue("a", &[1]);
        assert_eq!(started.recv().unwrap(), 1);
        writer.enqueue("a", &[2]);
        writer.enqueue("a", &[3]);
        assert_eq!(writer.read("a"), Some(vec![3]));
        resume.send(()).unwrap();
        writer.finish(|_, _| panic!());
        assert_eq!(started.into_iter().collect::<Vec<_>>(), vec![3]);
    }

    #[test]
    fn one_bad_tile_doesnt_stop_the_writer() {
        let (send, received) = mpsc::channel();
        let writer = Writer::start(move |path, _| {
            if path == "bad" {
                panic!("test write failed");
            }
            send.send(path.to_owned()).unwrap();
            true
        })
        .unwrap();
        assert!(writer.enqueue("bad", &[1]));
        assert!(writer.enqueue("good", &[2]));
        let mut retries = vec![];
        writer.finish(|path, _| {
            retries.push(path.to_owned());
            true
        });
        assert_eq!(received.into_iter().collect::<Vec<_>>(), ["good"]);
        assert_eq!(retries, ["bad"]);
    }

    #[test]
    fn failed_writes_are_recovered_on_disconnect() {
        let writer = Writer::start(|_, _| false).unwrap();
        writer.enqueue("a", &[5]);
        let mut saved = vec![];
        writer.finish(|_, bytes| {
            saved.extend_from_slice(bytes);
            true
        });
        assert_eq!(saved, vec![5]);
    }
}
