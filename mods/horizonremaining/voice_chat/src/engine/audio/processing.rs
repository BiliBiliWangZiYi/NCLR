use crate::net::{Activation, SPEECH_THRESHOLD};
use crate::opus::FRAME;

#[cfg(not(target_arch = "wasm32"))]
use nnnoiseless::DenoiseState;

pub(crate) struct ProcessedFrame {
    pub(crate) pcm: [i16; FRAME],
    pub(crate) level_db: f32,
    pub(crate) speech: Option<f32>,
}

impl ProcessedFrame {
    fn new(pcm: [i16; FRAME], speech: Option<f32>) -> Self {
        let peak = pcm
            .iter()
            .fold(0i32, |peak, sample| peak.max(i32::from(*sample).abs()));
        let level_db = if peak > 0 {
            (20.0 * (peak as f32 / 32768.0).log10()).max(-127.0)
        } else {
            -127.0
        };
        Self {
            pcm,
            level_db,
            speech,
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
struct AutomaticGain {
    gain: f32,
}

#[cfg(not(target_arch = "wasm32"))]
impl AutomaticGain {
    fn new() -> Self {
        Self { gain: 1.0 }
    }

    fn update(&mut self, samples: &[f32], speech: f32) {
        if speech < SPEECH_THRESHOLD {
            return;
        }
        let rms = (samples
            .iter()
            .map(|sample| {
                let sample = sample.clamp(-1.0, 1.0);
                sample * sample
            })
            .sum::<f32>()
            / samples.len().max(1) as f32)
            .sqrt();
        if rms < 0.001 {
            return;
        }
        let desired = (0.1 / rms).clamp(0.25, 8.0);
        let speed = if desired < self.gain { 0.25 } else { 0.03 };
        self.gain = (self.gain + (desired - self.gain) * speed).clamp(0.25, 8.0);
    }
}

pub(crate) struct MicProcessor {
    #[cfg(not(target_arch = "wasm32"))]
    denoiser: Box<DenoiseState<'static>>,
    #[cfg(not(target_arch = "wasm32"))]
    denoiser_active: bool,
    #[cfg(not(target_arch = "wasm32"))]
    automatic: AutomaticGain,
}

impl MicProcessor {
    pub(crate) fn new() -> Self {
        Self {
            #[cfg(not(target_arch = "wasm32"))]
            denoiser: DenoiseState::new(),
            #[cfg(not(target_arch = "wasm32"))]
            denoiser_active: false,
            #[cfg(not(target_arch = "wasm32"))]
            automatic: AutomaticGain::new(),
        }
    }

    pub(crate) fn process(
        &mut self,
        samples: &[f32],
        gain: f32,
        auto_gain: bool,
        suppress_noise: bool,
        detect_speech: bool,
    ) -> ProcessedFrame {
        #[cfg(not(target_arch = "wasm32"))]
        let applied_gain = if auto_gain { self.automatic.gain } else { gain };
        #[cfg(target_arch = "wasm32")]
        let applied_gain = gain;
        #[cfg(not(target_arch = "wasm32"))]
        let mut raw = convert(samples, applied_gain);
        #[cfg(target_arch = "wasm32")]
        let raw = convert(samples, applied_gain);

        #[cfg(not(target_arch = "wasm32"))]
        {
            if !auto_gain && !suppress_noise && !detect_speech {
                self.denoiser_active = false;
                self.automatic.gain = 1.0;
                return ProcessedFrame::new(raw, None);
            }
            if !self.denoiser_active {
                self.denoiser = DenoiseState::new();
                self.denoiser_active = true;
            }

            let mut clean = [0i16; FRAME];
            let mut speech = 0.0;
            let halves = FRAME / DenoiseState::FRAME_SIZE;
            for half in 0..halves {
                let start = half * DenoiseState::FRAME_SIZE;
                let end = start + DenoiseState::FRAME_SIZE;
                let mut input = [0.0; DenoiseState::FRAME_SIZE];
                let mut output = [0.0; DenoiseState::FRAME_SIZE];
                for (input, sample) in input.iter_mut().zip(&raw[start..end]) {
                    *input = f32::from(*sample);
                }
                speech += self.denoiser.process_frame(&mut output, &input) / halves as f32;
                for (output, sample) in clean[start..end].iter_mut().zip(output) {
                    *output = sample.clamp(-32768.0, 32767.0) as i16;
                }
            }
            if auto_gain {
                self.automatic.update(samples, speech);
                if suppress_noise {
                    let ratio = self.automatic.gain / applied_gain;
                    for sample in &mut clean {
                        *sample = (f32::from(*sample) * ratio).clamp(-32768.0, 32767.0) as i16;
                    }
                } else {
                    raw = convert(samples, self.automatic.gain);
                }
            } else {
                self.automatic.gain = 1.0;
            }
            ProcessedFrame::new(if suppress_noise { clean } else { raw }, Some(speech))
        }

        #[cfg(target_arch = "wasm32")]
        {
            let _ = (auto_gain, suppress_noise, detect_speech);
            ProcessedFrame::new(raw, None)
        }
    }
}

pub(crate) fn voice_activated(
    activation: Activation,
    threshold_db: f32,
    level_db: f32,
    speech: Option<f32>,
) -> bool {
    match activation {
        Activation::Threshold => level_db > threshold_db,
        Activation::Speech => speech.map_or(level_db > threshold_db, |probability| {
            probability >= SPEECH_THRESHOLD
        }),
    }
}

fn convert(samples: &[f32], gain: f32) -> [i16; FRAME] {
    let mut pcm = [0i16; FRAME];
    for (output, sample) in pcm.iter_mut().zip(samples) {
        *output = (sample.clamp(-1.0, 1.0) * gain * 32767.0).clamp(-32768.0, 32767.0) as i16;
    }
    pcm
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bypassed_processing_keeps_manual_gain() {
        let mut processor = MicProcessor::new();
        let frame = processor.process(&[0.25; FRAME], 2.0, false, false, false);
        assert_eq!(frame.pcm, [16383; FRAME]);
        assert!(frame.level_db < -5.9 && frame.level_db > -6.1);
        assert_eq!(frame.speech, None);
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn rnnoise_processes_silence_without_changing_it() {
        let mut processor = MicProcessor::new();
        let frame = processor.process(&[0.0; FRAME], 1.0, false, true, true);
        assert_eq!(frame.pcm, [0; FRAME]);
        assert_eq!(frame.speech, Some(0.0));
        assert_eq!(frame.level_db, -127.0);
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn speech_detection_can_leave_audio_unfiltered() {
        let mut processor = MicProcessor::new();
        let samples: Vec<f32> = (0..FRAME)
            .map(|index| (index as f32 * 440.0 * std::f32::consts::TAU / 48_000.0).sin() * 0.2)
            .collect();
        let raw = processor.process(&samples, 1.0, false, false, false);
        let detected = processor.process(&samples, 1.0, false, false, true);
        assert_eq!(detected.pcm, raw.pcm);
        assert!(
            detected
                .speech
                .is_some_and(|value| (0.0..=1.0).contains(&value))
        );
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn automatic_gain_adapts_only_to_speech() {
        let mut automatic = AutomaticGain::new();
        automatic.update(&[0.001; FRAME], 0.0);
        assert_eq!(automatic.gain, 1.0);
        automatic.update(&[0.01; FRAME], 0.8);
        assert!(automatic.gain > 1.0);
        let gained = automatic.gain;
        automatic.update(&[0.001; FRAME], 0.1);
        assert_eq!(automatic.gain, gained);
        automatic.update(&[0.8; FRAME], 0.9);
        assert!(automatic.gain < gained);
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn automatic_gain_stays_within_safe_limits() {
        let mut automatic = AutomaticGain::new();
        for _ in 0..1000 {
            automatic.update(&[0.001; FRAME], 1.0);
        }
        assert!(automatic.gain > 7.99 && automatic.gain <= 8.0);
        for _ in 0..1000 {
            automatic.update(&[1.0; FRAME], 1.0);
        }
        assert!(automatic.gain >= 0.25 && automatic.gain < 0.251);
    }
}
