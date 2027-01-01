use super::{
    Activation, Activity, Controls, IDLE_LEVEL_DB, Mode, Redirect, SOURCE_IDLE, Shared,
    SpatialMode, Status,
};
use crate::audio::MicQueue;
use crate::audio::processing::{MicProcessor, voice_activated};
use crate::mix::{Frame, Mixer, attenuation, spatial};
use crate::opus::{Decoder, Encoder, FRAME};
use crate::proto::{In, Link, Out, Secret, Sound, SoundKind};
use std::collections::{BTreeMap, HashMap};
use std::net::{SocketAddr, ToSocketAddrs, UdpSocket};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

fn resolve(host: &str, port: u16) -> Result<SocketAddr, String> {
    let addrs: Vec<SocketAddr> = (host, port)
        .to_socket_addrs()
        .map_err(|e| format!("unknown voice host {host}: {e}"))?
        .collect();
    addrs
        .iter()
        .find(|a| a.is_ipv4())
        .or(addrs.first())
        .copied()
        .ok_or_else(|| format!("unknown voice host {host}"))
}

pub(super) fn run(
    secret: Secret,
    (server_host, server_port): (String, u16),
    redirect: Redirect,
    shared: &Arc<Shared>,
    mixer: &Arc<Mutex<Mixer>>,
    mic: Arc<MicQueue>,
    generation: u64,
) -> Result<(), String> {
    // The game connected to the SRV target, if any: so does the voice.
    let (game_host, _) = redirect(&server_host, server_port);
    let (host, port) = secret.voice_address(&game_host);
    let addr = resolve(&host, port)?;
    let socket = UdpSocket::bind(if addr.is_ipv4() {
        "0.0.0.0:0"
    } else {
        "[::]:0"
    })
    .map_err(|e| format!("no UDP socket: {e}"))?;
    socket
        .connect(addr)
        .map_err(|e| format!("voice server {addr}: {e}"))?;
    socket
        .set_read_timeout(Some(Duration::from_millis(50)))
        .map_err(|e| e.to_string())?;
    let keep_alive = Duration::from_millis(u64::from(secret.keep_alive) * 10);
    let own = secret.player;
    let link = Arc::new(Link::new(secret));
    let connected = Arc::new(AtomicBool::new(false));

    // The mic thread stops with this one, whatever ends it.
    let quit = Arc::new(AtomicBool::new(false));
    let mic_thread = {
        let (socket, link, shared, connected, quit) = (
            socket.try_clone().map_err(|e| e.to_string())?,
            link.clone(),
            shared.clone(),
            connected.clone(),
            quit.clone(),
        );
        std::thread::Builder::new()
            .name("voice_chat-mic".into())
            .spawn(move || mic_loop(&socket, &link, &shared, &mic, &quit, &connected))
            .map_err(|e| format!("starting microphone thread: {e}"))?
    };

    let send = |p: &Out| {
        if let Ok(datagram) = link.write(p) {
            let _ = socket.send(&datagram);
        }
    };
    let mut authenticated = false;
    let mut last_try: Option<Instant> = None;
    let mut last_keep_alive = Instant::now();
    let mut channels: HashMap<u128, Channel> = HashMap::new();
    let mut buf = vec![0u8; 4096];
    let result = loop {
        if shared.connection.load(Ordering::Relaxed) != generation {
            break Ok(());
        }
        let now = Instant::now();
        if !connected.load(Ordering::Relaxed) {
            if last_try.is_none_or(|t| now - t >= Duration::from_secs(1)) {
                last_try = Some(now);
                send(if authenticated {
                    &Out::ConnectionCheck
                } else {
                    &Out::Authenticate
                });
            }
        } else if now - last_keep_alive > keep_alive {
            break Err("the voice server stopped answering".into());
        }
        shared.prune(now);
        channels.retain(|_, c| now - c.used < SOURCE_IDLE);
        let n = match socket.recv(&mut buf) {
            Ok(n) => n,
            // Timeouts, and ICMP's "unreachable" until the server is up.
            Err(_) => continue,
        };
        let Ok(Some(packet)) = link.read(&buf[..n]) else {
            continue;
        };
        match packet {
            In::AuthenticateAck { nonce } => {
                if !authenticated {
                    authenticated = true;
                    *link.nonce.lock().unwrap() = nonce;
                    last_try = None;
                }
            }
            In::ConnectionCheckAck => {
                if authenticated && !connected.swap(true, Ordering::Relaxed) {
                    shared.set_status(Status::Connected);
                    last_keep_alive = now;
                }
            }
            In::KeepAlive => {
                last_keep_alive = now;
                send(&Out::KeepAlive);
            }
            In::Ping { id, timestamp } => send(&Out::Ping { id, timestamp }),
            In::Sound(sound) => {
                if !shared.controls.lock().unwrap().disabled {
                    play(sound, own, shared, mixer, &mut channels);
                }
            }
        }
    };
    connected.store(false, Ordering::Relaxed);
    quit.store(true, Ordering::Relaxed);
    let _ = mic_thread.join();
    result
}

struct Channel {
    decoder: Decoder,
    last: i64,
    used: Instant,
    pending: BTreeMap<i64, Sound>,
    pending_since: Option<Instant>,
}

impl Channel {
    fn accept(&mut self, sound: Sound, now: Instant) -> Vec<Sound> {
        if self.last < 0 || sound.sequence == self.last + 1 {
            return self.drain(sound);
        }
        if sound.sequence <= self.last {
            return Vec::new();
        }
        self.pending.insert(sound.sequence, sound);
        self.pending_since.get_or_insert(now);
        let expired = self
            .pending_since
            .is_some_and(|since| now.saturating_duration_since(since) >= Duration::from_millis(60));
        if self.pending.len() <= 8 && !expired {
            return Vec::new();
        }
        self.pending
            .pop_first()
            .map_or_else(Vec::new, |(_, sound)| self.drain(sound))
    }

    fn drain(&mut self, sound: Sound) -> Vec<Sound> {
        let mut ready = vec![sound];
        loop {
            let next = ready.last().unwrap().sequence + 1;
            let Some(sound) = self.pending.remove(&next) else {
                break;
            };
            ready.push(sound);
        }
        if self.pending.is_empty() {
            self.pending_since = None;
        }
        ready
    }
}

const MAX_CATEGORY_VOLUME: f32 = 4.0;

fn source_volume(
    controls: &Controls,
    parents: &HashMap<String, Option<String>>,
    sender: u128,
    category: Option<&str>,
) -> f32 {
    if let Some(volume) = controls.player_volumes.get(&sender) {
        return controls.volume * volume;
    }
    let id = category.unwrap_or("other");
    let volume = controls.category_volumes.get(id).copied().unwrap_or(1.0);
    let parent = parents.get(id).and_then(Option::as_ref).and_then(|parent| {
        parents
            .get(parent)
            .is_some_and(Option::is_none)
            .then_some(parent)
    });
    let effective = parent.map_or(volume, |parent| {
        (volume
            * controls
                .category_volumes
                .get(parent)
                .copied()
                .unwrap_or(1.0))
        .min(MAX_CATEGORY_VOLUME)
    });
    controls.volume * effective
}

fn spatial_gains(
    mode: SpatialMode,
    listener: &crate::mix::Listener,
    at: [f64; 3],
    distance: f32,
) -> Option<[f32; 2]> {
    match mode {
        SpatialMode::Normal => spatial(listener, at, distance),
        SpatialMode::Reduced => {
            let d = [
                at[0] - listener.eye[0],
                at[1] - listener.eye[1],
                at[2] - listener.eye[2],
            ];
            let actual = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt() as f32;
            attenuation(actual, distance).map(|level| [level, level])
        }
        SpatialMode::Disabled => Some([1.0, 1.0]),
    }
}

/// `AudioChannel.run` and `writeToSpeaker`: decode in order, conceal what
/// was lost, and place the voice where its sender is.
fn play(
    s: Sound,
    own: u128,
    shared: &Shared,
    mixer: &Mutex<Mixer>,
    channels: &mut HashMap<u128, Channel>,
) {
    let reorder = shared.controls.lock().unwrap().packet_buffering;
    play_with_buffer(s, own, shared, mixer, channels, reorder);
}

fn play_with_buffer(
    s: Sound,
    own: u128,
    shared: &Shared,
    mixer: &Mutex<Mixer>,
    channels: &mut HashMap<u128, Channel>,
    reorder: bool,
) {
    let now = Instant::now();
    shared.sources.lock().unwrap().insert(s.sender, now);
    let ch = match channels.entry(s.channel) {
        std::collections::hash_map::Entry::Occupied(e) => e.into_mut(),
        std::collections::hash_map::Entry::Vacant(e) => match Decoder::new() {
            Ok(decoder) => e.insert(Channel {
                decoder,
                last: -1,
                used: now,
                pending: BTreeMap::new(),
                pending_since: None,
            }),
            Err(_) => return,
        },
    };
    ch.used = now;
    if s.data.is_empty() {
        // The sender stopped talking.
        ch.last = -1;
        ch.pending.clear();
        ch.pending_since = None;
        ch.decoder.reset();
        mixer.lock().unwrap().end(s.channel);
        shared.talking.lock().unwrap().remove(&s.sender);
        return;
    }
    if reorder && s.sequence >= 0 {
        let pending = ch.accept(s, now);
        for sound in pending {
            play_with_buffer(sound, own, shared, mixer, channels, false);
        }
        return;
    }
    ch.pending.clear();
    ch.pending_since = None;
    let mut frames = Vec::new();
    if s.sequence < 0 {
        // A plugin's raw 16 bit little-endian PCM.
        let pcm: Vec<i16> = s
            .data
            .as_chunks::<2>()
            .0
            .iter()
            .map(|b| i16::from_le_bytes(*b))
            .collect();
        frames.extend(pcm.chunks(FRAME).map(|c| {
            let mut f = c.to_vec();
            f.resize(FRAME, 0);
            f
        }));
    } else {
        if ch.last >= 0 && s.sequence <= ch.last {
            return;
        }
        let mut lost = if ch.last >= 0 {
            s.sequence - ch.last - 1
        } else {
            0
        };
        if lost > 5 {
            ch.decoder.reset();
            lost = 0;
        }
        for i in 0..lost {
            frames.push(if i == lost - 1 {
                ch.decoder.decode(Some(&s.data), true)
            } else {
                ch.decoder.decode(None, false)
            });
        }
        frames.push(ch.decoder.decode(Some(&s.data), false));
        ch.last = s.sequence;
    }

    {
        let recording = shared.recording.lock().unwrap().clone();
        if let Some(recording) = recording {
            for frame in &frames {
                recording.source(s.channel, frame.clone());
            }
        }
    }
    let (volume, listener, mode) = {
        let c = shared.controls.lock().unwrap();
        let parents = shared.category_parents.lock().unwrap();
        let volume = source_volume(&c, &parents, s.sender, s.category.as_deref());
        let mode = c.spatial_mode;
        (volume, *shared.listener.lock().unwrap(), mode)
    };
    let gain = match s.kind {
        SoundKind::Group => Some([1.0, 1.0]),
        SoundKind::Entity { .. } if s.sender == own => Some([1.0, 1.0]),
        SoundKind::Entity { distance, .. } => {
            let at = shared.players.lock().unwrap().get(&s.sender).copied();
            at.and_then(|at| spatial_gains(mode, &listener, at, distance))
        }
        SoundKind::Location { at, distance } => spatial_gains(mode, &listener, at, distance),
    };
    let Some(gain) = gain else { return };
    let gain = gain.map(|g| g * volume);
    let mut m = mixer.lock().unwrap();
    for f in frames {
        m.push(
            s.channel,
            Frame {
                pcm: f.iter().map(|&v| f32::from(v) / 32768.0).collect(),
                gain,
            },
        );
    }
    drop(m);
    if gain.iter().any(|g| *g > 0.0) {
        let whispering = matches!(
            s.kind,
            SoundKind::Entity {
                whispering: true,
                ..
            }
        );
        shared
            .talking
            .lock()
            .unwrap()
            .insert(s.sender, (now, whispering));
        let mut activity = shared.activity.lock().unwrap();
        let entry = activity.entry(s.sender).or_insert(Activity {
            last: now,
            count: 0,
        });
        entry.last = now;
        entry.count = entry.count.saturating_add(1);
    }
}

/// `MicThread`: each 20 ms frame of the microphone, sent while push to talk
/// is held or voice activation accepts it, and a little after.
fn mic_loop(
    socket: &UdpSocket,
    link: &Link,
    shared: &Shared,
    mic: &MicQueue,
    stop: &AtomicBool,
    connected: &AtomicBool,
) {
    let mut encoder = match Encoder::new(link.secret.opus_application(), link.secret.mtu) {
        Ok(e) => e,
        Err(e) => {
            *shared.mic_error.lock().unwrap() = Some(e);
            return;
        }
    };
    let mut processor = MicProcessor::new();
    let mut sequence: i64 = 0;
    let mut sending = false;
    let mut hold = 0u32;
    let send = |p: &Out| {
        if let Ok(datagram) = link.write(p) {
            let _ = socket.send(&datagram);
        }
    };
    while !stop.load(Ordering::Relaxed) {
        let frame: Vec<f32> = {
            let mut q = mic.samples.lock().unwrap();
            while q.len() < FRAME && !stop.load(Ordering::Relaxed) {
                q = mic
                    .ready
                    .wait_timeout(q, Duration::from_millis(100))
                    .unwrap()
                    .0;
            }
            if stop.load(Ordering::Relaxed) {
                return;
            }
            if q.len() < FRAME {
                drop(q);
                shared.transmitting.store(false, Ordering::Relaxed);
                shared
                    .mic_level
                    .store(IDLE_LEVEL_DB.to_bits(), Ordering::Relaxed);
                shared.mic_speech.store(0, Ordering::Relaxed);
                let recording = shared.recording.lock().unwrap().clone();
                if let Some(recording) = recording {
                    recording.microphone(&[0; FRAME]);
                }
                continue;
            }
            q.drain(..FRAME).collect()
        };
        let c = shared.controls.lock().unwrap().mic();
        let processed = processor.process(
            &frame,
            c.mic_gain,
            c.auto_gain,
            c.noise_suppression,
            c.activation == Activation::Speech,
        );
        let pcm = processed.pcm;
        let db = processed.level_db;
        shared.mic_level.store(db.to_bits(), Ordering::Relaxed);
        shared.mic_speech.store(
            processed.speech.unwrap_or_default().to_bits(),
            Ordering::Relaxed,
        );
        let recording = shared.recording.lock().unwrap().clone();
        if let Some(recording) = recording {
            recording.microphone(&pcm);
        }

        let can = connected.load(Ordering::Relaxed) && !c.muted && !c.disabled;
        let mut talk = can
            && match c.mode {
                Mode::PushToTalk => c.ptt || c.whisper,
                Mode::Voice => voice_activated(c.activation, c.threshold_db, db, processed.speech),
            };
        if talk {
            hold = if c.mode == Mode::PushToTalk { 5 } else { 25 };
        } else if can && hold > 0 {
            hold -= 1;
            talk = true;
        }
        if talk {
            if let Ok(data) = encoder.encode(&pcm) {
                send(&Out::Mic {
                    data,
                    sequence,
                    whispering: c.whisper,
                });
                sequence += 1;
                sending = true;
            }
        } else if sending {
            send(&Out::Mic {
                data: Vec::new(),
                sequence,
                whispering: false,
            });
            sequence += 1;
            encoder.reset();
            sending = false;
            hold = 0;
        }
        shared.transmitting.store(sending, Ordering::Relaxed);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn threshold_and_speech_activation_have_distinct_decisions() {
        assert!(voice_activated(Activation::Threshold, -50.0, -40.0, None));
        assert!(!voice_activated(Activation::Threshold, -50.0, -60.0, None));
        assert!(voice_activated(Activation::Speech, -10.0, -60.0, Some(0.8)));
        assert!(!voice_activated(
            Activation::Speech,
            -80.0,
            -20.0,
            Some(0.2)
        ));
    }

    #[test]
    fn speech_activation_falls_back_to_db_without_rnnoise() {
        assert!(voice_activated(Activation::Speech, -50.0, -40.0, None));
        assert!(!voice_activated(Activation::Speech, -50.0, -60.0, None));
    }

    fn sound(sequence: i64) -> Sound {
        Sound {
            channel: 1,
            sender: 1,
            data: vec![1],
            sequence,
            kind: SoundKind::Group,
            category: None,
        }
    }

    fn test_channel() -> Channel {
        Channel {
            decoder: Decoder::new().unwrap(),
            last: 0,
            used: Instant::now(),
            pending: BTreeMap::new(),
            pending_since: None,
        }
    }

    #[test]
    fn packet_buffer_reorders_without_unbounded_waiting() {
        let mut channel = test_channel();
        let now = Instant::now();
        assert!(channel.accept(sound(2), now).is_empty());
        assert!(channel.accept(sound(4), now).is_empty());
        let ready = channel.accept(sound(1), now);
        assert_eq!(ready.iter().map(|s| s.sequence).collect::<Vec<_>>(), [1, 2]);
        channel.last = 2;
        let ready = channel.accept(sound(3), now);
        assert_eq!(ready.iter().map(|s| s.sequence).collect::<Vec<_>>(), [3, 4]);

        let mut channel = test_channel();
        assert!(channel.accept(sound(2), now).is_empty());
        channel.pending_since = Some(now - Duration::from_millis(61));
        let ready = channel.accept(sound(4), now);
        assert_eq!(ready.iter().map(|s| s.sequence).collect::<Vec<_>>(), [2]);
        for sequence in 10..30 {
            channel.accept(sound(sequence), now);
            assert!(channel.pending.len() <= 8);
        }
    }

    #[test]
    fn microphone_waits_for_a_full_frame_without_stopping() {
        use crate::buf::PacketReader;

        fn receive(socket: &UdpSocket, link: &Link, timeout: Duration) -> Option<(Vec<u8>, i64)> {
            socket.set_read_timeout(Some(timeout)).unwrap();
            let mut datagram = [0u8; 2048];
            let n = socket.recv(&mut datagram).ok()?;
            let mut reader = PacketReader::new(&datagram[..n]);
            assert_eq!(reader.u8().unwrap(), crate::proto::MAGIC);
            reader.uuid().unwrap();
            let sealed = reader.byte_array(crate::proto::MAX_PACKET).unwrap();
            let plain = link.crypt.decrypt(sealed).unwrap();
            let mut reader = PacketReader::new(&plain);
            assert_eq!(reader.u8().unwrap(), 1);
            let data = reader.byte_array(crate::proto::MAX_OPUS).unwrap().to_vec();
            Some((data, reader.i64().unwrap()))
        }

        let receiver = UdpSocket::bind("127.0.0.1:0").unwrap();
        let sender = UdpSocket::bind("127.0.0.1:0").unwrap();
        sender.connect(receiver.local_addr().unwrap()).unwrap();
        let link = Link::new(Secret {
            compat: crate::proto::COMPAT_26,
            key: [7; 16],
            connection_id: None,
            port: receiver.local_addr().unwrap().port(),
            player: 1,
            codec: 0,
            mtu: 1275,
            distance: 48.0,
            keep_alive: 1000,
            groups: true,
            voice_host: String::new(),
            allow_recording: false,
        });
        let shared = Shared::default();
        shared.controls.lock().unwrap().ptt = true;
        let mic = MicQueue::default();
        let stop = AtomicBool::new(false);
        let connected = AtomicBool::new(true);
        let (prime, partial, full) = std::thread::scope(|scope| {
            let worker = scope.spawn(|| {
                mic_loop(&sender, &link, &shared, &mic, &stop, &connected);
            });
            mic.push(&[0.25; FRAME]);
            let prime = receive(&receiver, &link, Duration::from_secs(2));
            mic.push(&[0.25; FRAME / 2]);
            let partial = receive(&receiver, &link, Duration::from_millis(150));
            mic.push(&[0.25; FRAME / 2]);
            let full = receive(&receiver, &link, Duration::from_secs(2));
            stop.store(true, Ordering::Relaxed);
            mic.push(&[0.0; FRAME]);
            worker.join().unwrap();
            (prime, partial, full)
        });

        let (prime, prime_sequence) = prime.expect("initial audio packet");
        assert!(!prime.is_empty());
        assert_eq!(prime_sequence, 0);
        assert!(
            partial.is_none(),
            "a partial frame must not emit a stop packet: {partial:?}"
        );
        let (full, full_sequence) = full.expect("audio after both partial chunks");
        assert!(!full.is_empty());
        assert_eq!(full_sequence, 1);
    }

    #[test]
    fn spatial_modes_keep_distance_and_panning_separate() {
        let listener = crate::mix::Listener::default();
        let at = [-10.0, 0.0, 0.0];
        let normal = spatial_gains(SpatialMode::Normal, &listener, at, 48.0).unwrap();
        let reduced = spatial_gains(SpatialMode::Reduced, &listener, at, 48.0).unwrap();
        assert!(normal[0] < normal[1]);
        assert_eq!(reduced[0], reduced[1]);
        assert!(reduced[0] < 1.0);
        assert_eq!(
            spatial_gains(SpatialMode::Disabled, &listener, at, 48.0),
            Some([1.0, 1.0])
        );
    }

    #[test]
    fn category_volume_matches_svc_parent_rules() {
        let mut controls = Controls::default();
        controls.category_volumes.insert("music".into(), 0.5);
        controls.category_volumes.insert("ambient".into(), 0.5);
        controls.category_volumes.insert("other".into(), 0.25);
        controls.category_volumes.insert("loud".into(), 1.5);
        controls.category_volumes.insert("child".into(), 2.0);
        controls.category_volumes.insert("capped".into(), 2.0);
        controls.category_volumes.insert("max".into(), 2.0);
        let mut parents = HashMap::new();
        parents.insert("music".into(), Some("ambient".into()));
        parents.insert("ambient".into(), None);
        parents.insert("loud".into(), Some("ambient".into()));
        parents.insert("child".into(), Some("music".into()));
        parents.insert("capped".into(), Some("max".into()));
        parents.insert("max".into(), None);
        assert_eq!(source_volume(&controls, &parents, 1, Some("music")), 0.25);
        assert_eq!(source_volume(&controls, &parents, 1, Some("loud")), 0.75);
        assert_eq!(source_volume(&controls, &parents, 1, Some("child")), 2.0);
        assert_eq!(source_volume(&controls, &parents, 1, Some("capped")), 4.0);
        assert_eq!(source_volume(&controls, &parents, 1, None), 0.25);
        controls.player_volumes.insert(1, 0.8);
        assert_eq!(source_volume(&controls, &parents, 1, Some("music")), 0.8);
    }
}
