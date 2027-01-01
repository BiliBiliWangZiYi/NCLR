use super::MicQueue;
use super::processing::MicProcessor;
use crate::mix::{Frame, Mixer};
use crate::net::Shared;
use crate::opus::{FRAME, SAMPLE_RATE};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

pub(crate) const MIC_CHANNEL: u128 = u128::MAX;
pub(crate) const SPEAKER_CHANNEL: u128 = u128::MAX - 1;
pub(crate) const SPEAKER_DURATION: Duration = Duration::from_millis(400);

pub(crate) struct MicTest {
    stop: Arc<AtomicBool>,
    worker: Option<std::thread::JoinHandle<()>>,
    mic: Arc<MicQueue>,
    mixer: Arc<Mutex<Mixer>>,
}

impl MicTest {
    pub(crate) fn start(
        shared: Arc<Shared>,
        mic: Arc<MicQueue>,
        mixer: Arc<Mutex<Mixer>>,
    ) -> Result<Self, String> {
        let stop = Arc::new(AtomicBool::new(false));
        let flag = stop.clone();
        let test_mic = mic.clone();
        let test_mixer = mixer.clone();
        mic.start_test();
        let worker = std::thread::Builder::new()
            .name("voice_chat-mic-test".into())
            .spawn(move || {
                let mut processor = MicProcessor::new();
                while !flag.load(Ordering::Relaxed) {
                    let Some(samples) = test_mic.test_frame() else {
                        continue;
                    };
                    let controls = shared.controls.lock().unwrap().clone();
                    let processed = processor.process(
                        &samples,
                        controls.mic_gain,
                        controls.auto_gain,
                        controls.noise_suppression,
                        controls.activation == crate::Activation::Speech,
                    );
                    shared
                        .mic_level
                        .store(processed.level_db.to_bits(), Ordering::Relaxed);
                    shared.mic_speech.store(
                        processed.speech.unwrap_or_default().to_bits(),
                        Ordering::Relaxed,
                    );
                    test_mixer.lock().unwrap().push(
                        MIC_CHANNEL,
                        Frame {
                            pcm: processed
                                .pcm
                                .iter()
                                .map(|sample| f32::from(*sample) / 32768.0)
                                .collect(),
                            gain: [1.0, 1.0],
                        },
                    );
                }
            })
            .map_err(|e| {
                mic.stop_test();
                format!("starting microphone test: {e}")
            })?;
        Ok(Self {
            stop,
            worker: Some(worker),
            mic,
            mixer,
        })
    }
}

impl Drop for MicTest {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        self.mic.stop_test();
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
        self.mixer.lock().unwrap().stop(MIC_CHANNEL);
    }
}

pub(crate) fn speaker_frames() -> Vec<Frame> {
    let total = SPEAKER_DURATION.as_secs_f32() * SAMPLE_RATE as f32;
    (0..total as usize / FRAME)
        .map(|frame| {
            let pcm = (0..FRAME)
                .map(|index| {
                    let offset = (frame * FRAME + index) as f32;
                    let envelope = (offset / 96.0).min((total - offset) / 96.0).clamp(0.0, 1.0);
                    (offset * 660.0 * std::f32::consts::TAU / SAMPLE_RATE as f32).sin()
                        * 0.2
                        * envelope
                })
                .collect();
            Frame {
                pcm,
                gain: [1.0, 1.0],
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::net::{Activation, Mode};

    #[test]
    fn microphone_test_has_an_independent_bounded_queue() {
        let mic = MicQueue::default();
        mic.start_test();
        mic.push(&[0.25; FRAME]);
        assert_eq!(mic.samples.lock().unwrap().len(), FRAME);
        assert_eq!(mic.test_frame().unwrap(), vec![0.25; FRAME]);
        mic.stop_test();
        mic.push(&[0.5; FRAME]);
        assert!(mic.test_frame().is_none());
    }

    #[test]
    fn microphone_test_processes_audio_and_stops_on_drop() {
        let shared = Arc::new(Shared::default());
        {
            let mut controls = shared.controls.lock().unwrap();
            controls.mode = Mode::PushToTalk;
            controls.activation = Activation::Threshold;
        }
        let mic = Arc::new(MicQueue::default());
        let mixer = Arc::new(Mutex::new(Mixer::default()));
        let test = MicTest::start(shared, mic.clone(), mixer.clone()).unwrap();
        mic.push(&[0.5; FRAME]);
        for _ in 0..50 {
            if mixer.lock().unwrap().voices() > 0 {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(mixer.lock().unwrap().voices() > 0);
        drop(test);
        assert_eq!(mixer.lock().unwrap().voices(), 0);
        mic.push(&[0.5; FRAME]);
        assert!(mic.test_frame().is_none());
    }

    #[test]
    fn speaker_test_is_a_short_finite_tone() {
        let frames = speaker_frames();
        assert_eq!(frames.len(), 20);
        assert!(frames.iter().all(|frame| frame.pcm.len() == FRAME));
        assert_eq!(frames[0].pcm[0], 0.0);
        assert!(
            frames
                .iter()
                .flat_map(|frame| frame.pcm.iter())
                .all(|sample| sample.is_finite())
        );
        assert!(frames.last().unwrap().pcm[FRAME - 1].abs() < 0.01);
    }
}
