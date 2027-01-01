use crate::opus::{FRAME, SAMPLE_RATE};
use std::collections::HashMap;
use std::fs::{File, create_dir_all};
use std::io::{BufWriter, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::time::{Duration, Instant, SystemTime};

const QUEUE: usize = 256;

static UNIQUE: AtomicU64 = AtomicU64::new(0);

enum Event {
    Microphone {
        at: Instant,
        pcm: Box<[i16; FRAME]>,
    },
    Source {
        channel: u128,
        at: Instant,
        pcm: Vec<i16>,
    },
}

pub(crate) struct Recording {
    sender: Mutex<Option<mpsc::SyncSender<Event>>>,
    worker: Option<std::thread::JoinHandle<()>>,
    error: Arc<Mutex<Option<String>>>,
    started: Instant,
    path: PathBuf,
}

impl Recording {
    pub(crate) fn start() -> Result<Self, String> {
        let stamp = SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();
        let unique = UNIQUE.fetch_add(1, Ordering::Relaxed);
        let path = std::env::current_dir()
            .map_err(|e| e.to_string())?
            .join("voice_chat")
            .join("recordings")
            .join(format!("{stamp}-{unique}"));
        Self::start_at(path)
    }

    fn start_at(path: PathBuf) -> Result<Self, String> {
        create_dir_all(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        let started = Instant::now();
        let (sender, receiver) = mpsc::sync_channel(QUEUE);
        let error = Arc::new(Mutex::new(None));
        let worker_error = error.clone();
        let worker_path = path.clone();
        let worker = std::thread::Builder::new()
            .name("voice_chat-recording".into())
            .spawn(move || record(&worker_path, started, receiver, &worker_error))
            .map_err(|e| format!("starting recording: {e}"))?;
        Ok(Self {
            sender: Mutex::new(Some(sender)),
            worker: Some(worker),
            error,
            started,
            path,
        })
    }

    pub(crate) fn microphone(&self, pcm: &[i16; FRAME]) {
        self.send(Event::Microphone {
            at: Instant::now(),
            pcm: Box::new(*pcm),
        });
    }

    pub(crate) fn source(&self, channel: u128, pcm: Vec<i16>) {
        self.send(Event::Source {
            channel,
            at: Instant::now(),
            pcm,
        });
    }

    fn send(&self, event: Event) {
        let result = self.sender.lock().unwrap().as_ref().map(|sender| {
            sender.try_send(event).map_err(|e| match e {
                mpsc::TrySendError::Full(_) => "recording queue is full".to_owned(),
                mpsc::TrySendError::Disconnected(_) => "recording writer stopped".to_owned(),
            })
        });
        if let Some(Err(error)) = result {
            *self.error.lock().unwrap() = Some(error);
        }
    }

    pub(crate) fn duration(&self) -> Duration {
        self.started.elapsed()
    }

    pub(crate) fn path(&self) -> &Path {
        &self.path
    }

    pub(crate) fn take_error(&self) -> Option<String> {
        self.error.lock().unwrap().take()
    }
}

impl Drop for Recording {
    fn drop(&mut self) {
        self.sender.lock().unwrap().take();
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

const FRAMES_PER_SECOND: u128 = SAMPLE_RATE as u128 / FRAME as u128;

fn timeline_position(started: Instant, at: Instant) -> u64 {
    let elapsed = at.saturating_duration_since(started);
    let ticks = (elapsed.as_nanos() * FRAMES_PER_SECOND + 500_000_000) / 1_000_000_000;
    ticks as u64 * FRAME as u64
}

fn record(
    path: &Path,
    started: Instant,
    receiver: mpsc::Receiver<Event>,
    error: &Mutex<Option<String>>,
) {
    let mut microphone = None;
    let mut sources: HashMap<u128, WavWriter> = HashMap::new();
    let mut failure = None;
    while let Ok(event) = receiver.recv() {
        let result = match event {
            Event::Microphone { at, pcm } => {
                let writer = match microphone {
                    Some(ref mut writer) => Ok(writer),
                    None => match WavWriter::create(&path.join("microphone.wav")) {
                        Ok(writer) => Ok(microphone.insert(writer)),
                        Err(error) => Err(error),
                    },
                };
                let position = timeline_position(started, at);
                writer.and_then(|writer| writer.append_at(position, pcm.as_slice()))
            }
            Event::Source { channel, at, pcm } => {
                let writer = match sources.entry(channel) {
                    std::collections::hash_map::Entry::Occupied(entry) => Ok(entry.into_mut()),
                    std::collections::hash_map::Entry::Vacant(entry) => {
                        let file = path.join(format!("source-{channel:032x}.wav"));
                        match WavWriter::create(&file) {
                            Ok(writer) => Ok(entry.insert(writer)),
                            Err(error) => Err(error),
                        }
                    }
                };
                let position = timeline_position(started, at);
                writer.and_then(|writer| writer.append_at(position, &pcm))
            }
        };
        if let Err(io_error) = result {
            failure = Some(io_error.to_string());
            break;
        }
    }
    let mut total = timeline_position(started, Instant::now());
    if let Some(writer) = &microphone {
        total = total.max(writer.frames);
    }
    for writer in sources.values() {
        total = total.max(writer.frames);
    }
    if let Some(writer) = &mut microphone
        && let Err(io_error) = writer.finish(total)
    {
        failure.get_or_insert_with(|| io_error.to_string());
    }
    for writer in sources.values_mut() {
        if let Err(io_error) = writer.finish(total) {
            failure.get_or_insert_with(|| io_error.to_string());
        }
    }
    if let Some(failure) = failure {
        let mut slot = error.lock().unwrap();
        if slot.is_none() {
            *slot = Some(failure);
        }
    }
}

struct WavWriter {
    file: BufWriter<File>,
    frames: u64,
    finished: bool,
}

impl WavWriter {
    fn create(path: &Path) -> std::io::Result<Self> {
        let mut writer = Self {
            file: BufWriter::new(File::create(path)?),
            frames: 0,
            finished: false,
        };
        writer.header()?;
        Ok(writer)
    }

    fn append(&mut self, pcm: &[i16]) -> std::io::Result<()> {
        for sample in pcm {
            self.file.write_all(&sample.to_le_bytes())?;
            self.file.write_all(&sample.to_le_bytes())?;
        }
        self.frames += pcm.len() as u64;
        Ok(())
    }

    fn append_at(&mut self, position: u64, pcm: &[i16]) -> std::io::Result<()> {
        if position > self.frames {
            self.pad(position - self.frames)?;
        }
        self.append(pcm)
    }

    fn pad(&mut self, frames: u64) -> std::io::Result<()> {
        const ZERO: [u8; 4096] = [0; 4096];
        let mut bytes = frames.saturating_mul(4);
        while bytes > 0 {
            let chunk = bytes.min(ZERO.len() as u64) as usize;
            self.file.write_all(&ZERO[..chunk])?;
            bytes -= chunk as u64;
        }
        self.frames += frames;
        Ok(())
    }

    fn finish(&mut self, frames: u64) -> std::io::Result<()> {
        if frames > self.frames {
            self.pad(frames - self.frames)?;
        }
        self.finalize_file()
    }

    fn header(&mut self) -> std::io::Result<()> {
        let data = (self.frames * 4).min(u64::from(u32::MAX)) as u32;
        self.file.seek(SeekFrom::Start(0))?;
        self.file.write_all(b"RIFF")?;
        self.file
            .write_all(&36u32.saturating_add(data).to_le_bytes())?;
        self.file.write_all(b"WAVEfmt ")?;
        self.file.write_all(&16u32.to_le_bytes())?;
        self.file.write_all(&1u16.to_le_bytes())?;
        self.file.write_all(&2u16.to_le_bytes())?;
        self.file.write_all(&SAMPLE_RATE.to_le_bytes())?;
        self.file.write_all(&(SAMPLE_RATE * 4).to_le_bytes())?;
        self.file.write_all(&4u16.to_le_bytes())?;
        self.file.write_all(&16u16.to_le_bytes())?;
        self.file.write_all(b"data")?;
        self.file.write_all(&data.to_le_bytes())?;
        Ok(())
    }

    fn finalize_file(&mut self) -> std::io::Result<()> {
        if self.finished {
            return Ok(());
        }
        self.finished = true;
        self.header()?;
        self.file.flush()
    }

    fn finalize(&mut self) {
        if let Err(error) = self.finalize_file() {
            eprintln!("voice_chat: finalizing recording: {error}");
        }
    }
}

impl Drop for WavWriter {
    fn drop(&mut self) {
        self.finalize();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writes_standard_finalized_wav_tracks() {
        let path = PathBuf::from("target").join(format!(
            "recording-test-{}-{}",
            std::process::id(),
            UNIQUE.fetch_add(1, Ordering::Relaxed)
        ));
        {
            let recording = Recording::start_at(path.clone()).unwrap();
            recording.microphone(&[1000; FRAME]);
            recording.source(7, vec![1000, -1000]);
        }
        let microphone = std::fs::read(path.join("microphone.wav")).unwrap();
        let source =
            std::fs::read(path.join("source-00000000000000000000000000000007.wav")).unwrap();
        assert_eq!(&microphone[..4], b"RIFF");
        assert_eq!(&microphone[8..12], b"WAVE");
        assert_eq!(
            u32::from_le_bytes(microphone[24..28].try_into().unwrap()),
            SAMPLE_RATE
        );
        assert_eq!(
            u16::from_le_bytes(microphone[22..24].try_into().unwrap()),
            2
        );
        assert_eq!(microphone.len(), source.len());
        let microphone_data = u32::from_le_bytes(microphone[40..44].try_into().unwrap());
        assert_eq!(microphone_data as usize, microphone.len() - 44);
        assert_eq!(microphone_data as usize % (FRAME * 4), 0);
        assert!(microphone_data as usize >= FRAME * 4);
        let source_data = u32::from_le_bytes(source[40..44].try_into().unwrap());
        assert_eq!(source_data, microphone_data);
        let first = source[44..]
            .as_chunks::<2>()
            .0
            .iter()
            .position(|pair| *pair != [0, 0])
            .unwrap()
            * 2;
        assert_eq!(
            &source[44 + first..44 + first + 8],
            &[232, 3, 232, 3, 24, 252, 24, 252]
        );
        std::fs::remove_dir_all(path).unwrap();
    }
}
