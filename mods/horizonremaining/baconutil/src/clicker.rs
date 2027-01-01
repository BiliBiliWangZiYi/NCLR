use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Button {
    #[default]
    Left,
    Right,
}

impl Button {
    pub fn label(self) -> &'static str {
        match self {
            Self::Left => "Left",
            Self::Right => "Right",
        }
    }

    pub fn flip(&mut self) {
        *self = match self {
            Self::Left => Self::Right,
            Self::Right => Self::Left,
        };
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Settings {
    pub button: Button,
    pub delay_ms: u32,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            button: Button::Left,
            delay_ms: 500,
        }
    }
}

pub fn delay_ms(text: &str) -> Option<u32> {
    text.parse::<u32>().ok().filter(|&ms| ms > 0)
}

impl Settings {
    pub fn parse(mut fields: std::str::SplitWhitespace<'_>) -> Option<Self> {
        let button = match fields.next()? {
            "Left" => Button::Left,
            "Right" => Button::Right,
            _ => return None,
        };
        let delay_ms = delay_ms(fields.next()?)?;
        Some(Self { button, delay_ms })
    }
}

#[derive(Default)]
pub struct Clicker {
    last_click: Option<Instant>,
    pub scheduled: Option<Button>,
}

impl Clicker {
    pub fn tick(&mut self, now: Instant, settings: Settings) -> Option<Button> {
        let delay = Duration::from_millis(settings.delay_ms.into());
        if self
            .last_click
            .is_some_and(|last| now.duration_since(last) < delay)
        {
            return None;
        }
        // Don't dump missed clicks into the next tick after a lag spike
        self.last_click = Some(now);
        self.scheduled = Some(settings.button);
        self.scheduled
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clicks_until_stopped() {
        let mut clicks = Clicker::default();
        let start = Instant::now();
        let settings = Settings {
            button: Button::Right,
            delay_ms: 175,
        };
        for n in 0..5000 {
            let now = start + Duration::from_millis(n * 175);
            assert_eq!(clicks.tick(now, settings), Some(Button::Right));
            assert_eq!(
                clicks.tick(now + Duration::from_millis(174), settings),
                None
            );
        }
    }

    #[test]
    fn no_burst_after_a_stall() {
        let mut clicks = Clicker::default();
        let now = Instant::now();
        let settings = Settings::default();
        assert_eq!(clicks.tick(now, settings), Some(Button::Left));
        let later = now + Duration::from_secs(45);
        assert_eq!(clicks.tick(later, settings), Some(Button::Left));
        assert_eq!(clicks.tick(later, settings), None);
    }

    #[test]
    fn switching_buttons_keeps_the_delay() {
        let mut clicks = Clicker::default();
        let mut settings = Settings::default();
        let now = Instant::now();
        clicks.tick(now, settings);
        settings.button.flip();
        assert_eq!(clicks.tick(now, settings), None);
        assert_eq!(
            clicks.tick(now + Duration::from_millis(500), settings),
            Some(Button::Right)
        );
    }

    #[test]
    fn saved_settings() {
        let parse = |s: &str| Settings::parse(s.split_whitespace());
        assert_eq!(parse("Left 500"), Some(Settings::default()));
        assert!(parse("Right 0").is_none());
        assert!(parse("Left 4294967296").is_none());
        assert_eq!(parse("Right 4294967295").unwrap().delay_ms, u32::MAX);
        assert!(parse("Left -1").is_none());
        assert!(parse("wrong 10").is_none());
    }
}
