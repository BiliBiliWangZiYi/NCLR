//! What the client tells the server once a minute: 18 numbers, nothing else. The same file is in
//! `fpsprof` and `fpsprof_server`; a change needs a new `VERSION`.

pub const REPORT: &str = "fpsprof:minute";
pub const PING: &str = "fpsprof:ping";
pub const VERSION: u8 = 1;

macro_rules! summary {
    ($($(#[$doc:meta])* $name:ident),* $(,)?) => {
        #[derive(Clone, Copy, Debug, Default, PartialEq)]
        pub struct Summary { $($(#[$doc])* pub $name: u16),* }
        impl Summary {
            pub const FIELDS: &'static [&'static str] = &[$(stringify!($name)),*];
            pub const BYTES: usize = 1 + 2 * Self::FIELDS.len();
            pub fn values(&self) -> [u16; Self::FIELDS.len()] { [$(self.$name),*] }
            fn from_values(v: [u16; Self::FIELDS.len()]) -> Self {
                let [$($name),*] = v;
                Self { $($name),* }
            }
        }
    };
}

summary! {
    /// Seconds the summary covers.
    seconds,
    /// Of those, seconds the window was in the background (its frames are not counted).
    background_s,
    fps_x10,
    /// FPS of the slowest 1% of frames.
    low1_x10,
    /// The longest frame.
    max_ms,
    /// Frames longer than 50, 100 and 250 ms.
    over50,
    over100,
    over250,
    /// Frames over 50 ms in which a chunk arrived.
    slow_with_chunks,
    /// Chunks received.
    chunks,
    ping,
    ping_max,
    jitter_x10,
    pings_sent,
    pings_lost,
    /// Blocks the player placed or broke, and those the server put back.
    blocks,
    blocks_undone,
    render_distance,
}

impl Summary {
    pub fn write(&self) -> Vec<u8> {
        let mut b = Vec::with_capacity(Self::BYTES);
        b.push(VERSION);
        for v in self.values() {
            b.extend_from_slice(&v.to_le_bytes());
        }
        b
    }

    /// None for another version or length.
    pub fn read(bytes: &[u8]) -> Option<Self> {
        if bytes.len() != Self::BYTES || bytes[0] != VERSION {
            return None;
        }
        let mut v = [0u16; Self::FIELDS.len()];
        for (v, b) in v.iter_mut().zip(bytes[1..].as_chunks::<2>().0) {
            *v = u16::from_le_bytes(*b);
        }
        Some(Self::from_values(v))
    }
}
