//! Plays the recorded voice of a line of dialogue, from the Voices of Wynn project's server.
//! After Voices of Wynn (AGPL-3.0); the recordings are theirs and are only streamed.
use lewton::inside_ogg::OggStreamReader;
use mod_api::HttpOutcome;
use std::collections::HashMap;
use std::io::Cursor;
use std::sync::OnceLock;

pub const FROM: &str = "https://audio.voicesofwynn.com/sounds/";
/// A line is said once its text has stood still this long and come this often.
const STILL: u64 = 250;
const TIMES: u32 = 7;
/// After this long without dialogue the same line may be said again.
const FORGET: u64 = 3000;
/// How much of a line tells it from all others, for the lines the table marks so.
const EARLY: usize = 20;

struct Lines {
    whole: HashMap<u64, String>,
    starts: HashMap<u64, String>,
}

fn lines() -> &'static Lines {
    static LINES: OnceLock<Lines> = OnceLock::new();
    LINES.get_or_init(|| {
        let mut lines = Lines { whole: HashMap::new(), starts: HashMap::new() };
        for (stem, list) in crate::table_voices::DATA.lines().filter_map(|line| line.split_once('\t')) {
            for entry in list.split(' ') {
                let Some(at) = entry.find([':', '~']) else { continue };
                let Ok(hash) = u64::from_str_radix(&entry[at + 1..], 16) else { continue };
                let file = if at == 0 { stem.to_owned() } else { format!("{stem}-{}", &entry[..at]) };
                let map = if entry.as_bytes()[at] == b':' { &mut lines.whole } else { &mut lines.starts };
                map.insert(hash, file);
            }
        }
        lines
    })
}

/// A line as the project writes it in its index: what `URLEncoder` leaves, without its signs.
fn key(text: &str) -> String {
    let mut out = String::new();
    for c in text.trim().chars() {
        match c {
            '"' | '\'' | '‘' | '’' | '“' | '”' | '-' | '*' | '_' | ' ' => {}
            c if c.is_ascii_alphanumeric() || c == '.' => out.push(c.to_ascii_lowercase()),
            c => c.encode_utf8(&mut [0; 4]).bytes().for_each(|b| out.push_str(&format!("{b:02x}"))),
        }
    }
    out
}

fn digest(key: &str) -> u64 {
    let hash = key.bytes().fold(0xCBF2_9CE4_8422_2325_u64, |h, b| (h ^ u64::from(b)).wrapping_mul(0x100_0000_01B3));
    (hash ^ hash >> 44) & ((1 << 44) - 1)
}

/// The recording of a finished line such as `Aledar: Hello!`.
pub fn recording(line: &str) -> Option<&'static str> {
    lines().whole.get(&digest(&key(line))).map(String::as_str)
}

fn recording_early(speaker: &str, body: &str) -> Option<&'static str> {
    let body = key(body);
    let start = (body.len() > EARLY).then(|| body.get(..EARLY)).flatten()?;
    lines().starts.get(&digest(&format!("{}3a{start}", key(speaker)))).map(String::as_str)
}

/// The recording of a line of chat, such as `[2/5] Aledar: Hello!`.
pub fn recording_in_chat(line: &str) -> Option<&'static str> {
    let line = line.trim();
    let said = line.strip_prefix('[').and_then(|rest| rest.split_once("] "));
    match said {
        Some((count, said)) if count.contains('/') && count.chars().all(|c| c.is_ascii_digit() || c == '/') => recording(said),
        _ => None,
    }
}

/// The sign before the first word in the dialogue box. A key hint (`to continue`) or a spell's name
/// can stand further ahead in the action bar.
const BOX: char = '\u{CFF8C}';

/// Whether the box waits for the player to press sneak. It says so ahead of the words, and only then;
/// a question with answers to pick from has to be answered by the player.
fn waits(bar: &str) -> bool {
    let Some((ahead, _)) = bar.split_once(BOX) else { return false };
    let asks = ["select", "choose", "pick an", "answer"].iter().any(|word| bar.to_lowercase().contains(&format!("to {word}")));
    ahead.contains(" to continue") && !asks
}

/// The speaker and the words in the dialogue box, from the whole action bar. Around them are only
/// signs of Wynncraft's own fonts: one between the lines of the box, more before the speaker.
fn dialogue(bar: &str) -> (Option<String>, String) {
    let sign = |c: char| c.is_control() || ('\u{E000}'..='\u{F8FF}').contains(&c) || c >= '\u{F0000}' || ('\u{CF000}'..='\u{D0FFF}').contains(&c);
    let Some((_, bar)) = bar.split_once(BOX) else { return (None, String::new()) };
    let mut parts: Vec<(usize, String)> = Vec::new();
    let mut signs = 0;
    for c in bar.chars() {
        if sign(c) {
            signs += 1;
            continue;
        }
        if signs > 0 || parts.is_empty() {
            parts.push((signs, String::new()));
        }
        signs = 0;
        parts.last_mut().unwrap().1.push(c);
    }
    let mut parts = parts.into_iter().skip_while(|(_, text)| !text.chars().any(char::is_alphabetic)).peekable();
    let Some((_, mut body)) = parts.next() else { return (None, String::new()) };
    while let Some((_, more)) = parts.next_if(|(signs, _)| *signs == 1) {
        body = format!("{body} {more}");
    }
    let speaker = parts.next().map(|(_, name)| crate::feeds::clean(&name)).filter(|name| !name.is_empty());
    (speaker, body.split_whitespace().collect::<Vec<_>>().join(" "))
}

struct Line {
    speaker: Option<String>,
    body: String,
    since: u64,
    times: u32,
    done: bool,
}

impl Line {
    fn whole(&self) -> String {
        self.speaker.as_ref().map_or_else(|| self.body.clone(), |name| format!("{name}: {}", self.body))
    }
}

/// Follows the dialogue box, whose text is typed out letter by letter.
#[derive(Default)]
pub struct Voice {
    line: Option<Line>,
    /// What was started for the line in the box, perhaps before it was finished.
    early: Option<&'static str>,
    last: String,
    own: String,
    heard: u64,
    pub waiting: Option<u64>,
    /// The recording asked for, and when the one of the line in the box ends.
    asked: Option<&'static str>,
    ends: Option<u64>,
    /// Whether the box waits for sneak, and for how many more ticks the mod holds it.
    waits: bool,
    holds: u8,
}

/// A pause after the voice before the dialogue goes on.
const PAUSE: u64 = 400;
/// The tick sneak goes down and those until it goes up, four later (as Voices of Wynn does).
const HOLD: u8 = 5;

impl Voice {
    pub fn speaker(&self) -> Option<&str> {
        self.line.as_ref()?.speaker.as_deref()
    }

    /// The recording to play now, if the dialogue calls for one.
    pub fn hear(&mut self, bar: &str, own: &str, now: u64) -> Option<&'static str> {
        let (speaker, body) = dialogue(bar);
        self.waits = waits(bar);
        if body.is_empty() {
            let ended = self.finish();
            self.ends = None;
            self.line = None;
            self.early = None;
            return ended;
        }
        if now > self.heard + FORGET {
            self.last.clear();
        }
        self.heard = now;
        if self.own != own {
            self.own = own.to_owned();
        }
        self.read(speaker, body, now)
    }

    fn read(&mut self, speaker: Option<String>, body: String, now: u64) -> Option<&'static str> {
        let bare = |text: &str| text.split_whitespace().collect::<String>();
        let grows = self.line.as_ref().is_some_and(|old| bare(&body).starts_with(&bare(&old.body)) && (speaker.is_none() || speaker == old.speaker));
        let mut ended = None;
        match &mut self.line {
            Some(old) if grows && old.body == body => old.times += 1,
            Some(old) if grows => *old = Line { speaker: speaker.or(old.speaker.take()), body, since: now, times: 1, done: false },
            _ => {
                ended = self.finish();
                self.early = None;
                self.ends = None;
                self.line = Some(Line { speaker, body, since: now, times: 1, done: false });
            }
        }
        let line = self.line.as_ref()?;
        if self.early.is_none()
            && !line.done
            && let Some(file) = line.speaker.as_deref().and_then(|name| recording_early(name, &self.called(&line.body)))
            && recording(&self.last) != Some(file)
        {
            self.early = Some(file);
            return Some(file);
        }
        ended
    }

    pub fn ask(&mut self, file: &'static str, token: Option<u64>) {
        (self.asked, self.waiting, self.ends) = (Some(file), token, None);
    }

    /// The recording asked for plays from now on, for `length` milliseconds.
    pub fn plays(&mut self, now: u64, length: u64) {
        // It may be that of the line before.
        self.ends = (self.asked.is_some() && self.asked == self.early).then_some(now + length);
    }

    /// Starts pressing sneak, once for each line whose recording is over.
    pub fn go_on(&mut self, now: u64) {
        let whole = self.line.as_ref().is_some_and(|line| line.times >= TIMES && now >= line.since + STILL);
        if self.waits && whole && self.ends.is_some_and(|ends| now >= ends + PAUSE) {
            self.ends = None;
            self.holds = HOLD;
        }
    }

    /// Whether sneak goes down (true) or up (false) in this tick.
    pub fn holds(&mut self) -> Option<bool> {
        let left = self.holds;
        self.holds = left.saturating_sub(1);
        match left {
            HOLD => Some(true),
            1 => Some(false),
            _ => None,
        }
    }

    /// Leaves sneak to the player.
    pub fn rest(&mut self) {
        self.holds = 0;
    }

    pub fn tick(&mut self, now: u64) -> Option<&'static str> {
        let line = self.line.as_ref()?;
        if line.times >= TIMES && now >= line.since + STILL { self.finish() } else { None }
    }

    /// The recordings call every player "soldier". Only a finished name may be changed, or the line
    /// would seem to be another one halfway through.
    fn called(&self, text: &str) -> String {
        if self.own.is_empty() { text.to_owned() } else { text.replace(&self.own, "soldier") }
    }

    fn finish(&mut self) -> Option<&'static str> {
        let line = self.line.as_mut().filter(|line| !line.done)?;
        line.done = true;
        let whole = line.whole();
        let whole = self.called(&whole);
        if whole == self.last {
            return None;
        }
        let file = recording(&whole);
        self.last = whole;
        let new = file.filter(|_| file != self.early);
        self.early = file.or(self.early);
        new
    }
}

/// Who says a line of chat.
pub fn speaker_in_chat(line: &str) -> Option<&str> {
    Some(line.split_once("] ")?.1.split_once(": ")?.0)
}

/// Whether the name over an entity is the speaker's; under it stands what they are.
pub fn is_name_of(label: &str, speaker: &str) -> bool {
    label.lines().any(|line| crate::feeds::clean(line).trim() == speaker)
}

/// Where to play a voice: from the speaker, but never so far off that it can't be heard.
pub fn placed(speaker: [f64; 3], ear: [f64; 3]) -> [f64; 3] {
    const FAR: f64 = 7.0;
    let away: [f64; 3] = std::array::from_fn(|i| speaker[i] - ear[i]);
    let distance = away.iter().map(|v| v * v).sum::<f64>().sqrt();
    let share = if distance > FAR { FAR / distance } else { 1.0 };
    std::array::from_fn(|i| ear[i] + away[i] * share)
}

pub struct Sound {
    pub samples: Vec<i16>,
    pub rate: u32,
    pub channels: u16,
}

impl Sound {
    /// In milliseconds.
    pub fn length(&self) -> u64 {
        self.samples.len() as u64 * 1000 / (u64::from(self.rate) * self.channels as u64).max(1)
    }

    /// Only a sound with one channel can come from a place.
    pub fn single(self) -> Self {
        let channels = usize::from(self.channels);
        let samples = self.samples.chunks(channels).map(|all| (all.iter().map(|v| i32::from(*v)).sum::<i32>() / all.len() as i32) as i16);
        Self { samples: samples.collect(), channels: 1, ..self }
    }
}

pub fn decoded(outcome: &HttpOutcome) -> Option<Sound> {
    let HttpOutcome::Response { status: 200, body, .. } = outcome else { return None };
    let mut reader = OggStreamReader::new(Cursor::new(body.as_slice())).ok()?;
    let (rate, channels) = (reader.ident_hdr.audio_sample_rate, u16::from(reader.ident_hdr.audio_channels));
    let mut samples = Vec::new();
    while let Ok(Some(packet)) = reader.read_dec_packet_itl() {
        samples.extend(packet);
        if samples.len() > 20_000_000 {
            break;
        }
    }
    (!samples.is_empty() && (1..=2).contains(&channels)).then_some(Sound { samples, rate, channels })
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAID: &str = "Oh, soldier, there seems to be an  Item Identifier here for you to identify that rare helmet.";

    /// The action bar as Wynncraft sent it on 2026-12-26, with Doan speaking.
    const REAL: &str = "\u{CFF91}\u{1}\u{E060}\u{CFFFF}\u{E061}\u{CFFFF}\u{E063}\u{CFFFF}\u{E022}\u{CFFFF}\u{E026}\u{CFFFF}\u{E020}\u{CFFFF}\u{E061}\u{CFFFF}\u{E00D}\u{CFFFF}\u{E004}\u{CFFFF}\u{E061}\u{CFFFF}\u{E063}\u{CFFFF}\u{E024}\u{CFFFF}\u{E029}\u{CFFFF}\u{E024}\u{CFFFF}\u{E029}\u{CFFFF}\u{E061}\u{CFFFF}\u{E064}\u{D000A}\u{CFF98}\u{E00A}\u{CFFFF}\u{CFF98}\u{CFFF4}\u{E090}\u{CFFF3}\u{CFFA7}\u{E138}\u{CFFA5}\u{CFFFA}\u{E007}\u{CFFFE}\u{E006}\u{CFFFA}\u{CFF90}\u{E054}\u{CFF8F}\u{CFF80}\u{E003}\u{CFF7F}\u{CFFA0}\u{E000}\u{CFFEF}\u{CFF8C}Excuse me, sir... You, uh...wouldn't happen to know\u{CFF25}any really cheap stores around here, would you?\u{CFF99}\u{CFFCE}Doan\u{D001E}\u{D005A}\u{F002}\u{CFF75}\u{D0051}\u{F001}\u{CFF7E}\u{CFF9C}\u{E029}\u{CFFC2}\u{E020}\u{CFFFF}\u{E021}\u{CFFFF}\u{E021}\u{CFFFF}\u{E021}\u{CFFFF}\u{E021}\u{CFFFF}\u{E021}\u{CFFFF}\u{E021}\u{CFFFF}\u{E021}\u{CFFFF}\u{E021}\u{CFFFF}\u{E022}\u{D0020}\u{D001C}\u{E089}\u{CFFBC}\u{E080}\u{CFFFF}\u{E081}\u{CFFFF}\u{E081}\u{CFFFF}\u{E081}\u{CFFFF}\u{E081}\u{CFFFF}\u{E081}\u{CFFFF}\u{E081}\u{CFFFF}\u{E081}\u{CFFFF}\u{E081}\u{CFFFF}\u{E082}\u{CFFA6}\u{CFFA7}\u{E017}\u{CFFFF}\u{E013}\u{CFFFF}\u{E018}\u{CFFFF}\u{E015}\u{D0002}\u{E01F}\u{D0002}\u{E017}\u{CFFFF}\u{E013}\u{CFFFF}\u{E018}\u{CFFFF}\u{E015}\u{D0026}\u{D002D}\u{E011}\u{CFFFF}\u{E016}\u{CFFFF}\u{E015}\u{D0002}\u{E01F}\u{D0002}\u{E011}\u{CFFFF}\u{E016}\u{CFFFF}\u{E015}\u{CFFAC}";

    /// The same with a key hint ahead of the words.
    const HINTED: &str = "\u{CFF91}\u{1}\u{E060}\u{CFFFF}\u{E061}\u{CFFFF}\u{E063}\u{CFFFF}\u{E022}\u{CFFFF}\u{E023}\u{CFFFF}\u{E024}\u{CFFFF}\u{E061}\u{CFFFF}\u{E00D}\u{CFFFF}\u{E016}\u{CFFFF}\u{E061}\u{CFFFF}\u{E063}\u{CFFFF}\u{E025}\u{CFFFF}\u{E022}\u{CFFFF}\u{E022}\u{CFFFF}\u{E022}\u{CFFFF}\u{E061}\u{CFFFF}\u{E064}\u{D000A}\u{CFF98}\u{E00A}\u{CFFFF}\u{CFF98}\u{CFFEF}\u{CFFFF}\u{1}\u{E031}\u{CFFEF}\u{CFFF4}\u{E090}\u{CFFF3}\u{CFFFA}\u{E007}\u{CFFFE}\u{E007}\u{CFFFA}\u{CFFA7}\u{E111}\u{CFFA5}\u{CF800}\u{A7}0\u{E003}\u{CFFFF}\u{E003}\u{CFFFF}\u{E003}\u{CFFFF}\u{E003}\u{CFFFF}\u{E003}\u{CFFFF}\u{E003}\u{CFFFF}\u{E003}\u{CFFFF}\u{E003}\u{CFFFF}\u{E003}\u{CFFFF}\u{E003}\u{CFFFF}\u{E003}\u{CFFFF}\u{E003}\u{CFFFF}\u{E003}\u{CFFFF}\u{E003}\u{CFFFF}\u{E003}\u{CFFFF}\u{E003}\u{CF7FF}\u{CFF90}\u{E000}\u{CFF8F}\u{CFFD7}\u{E000} to continue\u{CFFD6}\u{CFF90}\u{E016}\u{CFF8F}\u{CFF80}\u{E003}\u{CFF7F}\u{CFFA0}\u{E000}\u{CFFEF}\u{CFF8C}W-Woah there, short nose! What are you doing,\u{CFF32}barging into my home?!\u{D0011}\u{CFFCC}Korun\u{D001B}\u{D0051}\u{F001}\u{CFF7E}\u{D005A}\u{F002}\u{CFF75}";

    fn boxed(speaker: Option<&str>, body: &str) -> String {
        let name = speaker.map(|name| format!("\u{CFF99}\u{CFFCE}{name}")).unwrap_or_default();
        format!("\u{CFF91}\u{1}\u{E060}\u{CFF8C}{body}{name}\u{D001E}\u{F002}")
    }

    #[test]
    fn a_real_dialogue_box_is_read() {
        let (speaker, body) = dialogue(REAL);
        assert_eq!(speaker.as_deref(), Some("Doan"));
        assert_eq!(recording(&format!("Doan: {body}")), Some("acquiringcredentials-doan-6"));
        let cast = REAL.replacen('\u{E138}', "Uppercut Cast!\u{CFFFF} -26", 1);
        assert_eq!(dialogue(&cast), (speaker, body));
        assert_eq!(dialogue("\u{E138}Charge Cast!\u{CFFFF} -17"), (None, String::new()));
        assert_eq!(dialogue(&boxed(None, "A cold wind blows.")), (None, "A cold wind blows.".to_owned()));
        assert_eq!(dialogue("\u{CFF91}\u{1}\u{E060} \u{CFFFF}"), (None, String::new()));
        let (speaker, body) = dialogue(HINTED);
        assert_eq!(recording(&format!("{}: {body}", speaker.unwrap())), Some("purpleandblue-korun-1"));
        let mut voice = Voice::default();
        assert_eq!(voice.hear(REAL, "", 9000), Some("acquiringcredentials-doan-6"));
    }

    #[test]
    fn sneak_is_pressed_once_after_the_voice() {
        const FILE: &str = "purpleandblue-korun-1";
        let play = |bar: &str, own_voice: bool| {
            let mut voice = Voice::default();
            let mut held = Vec::new();
            for now in (9000..20_000).step_by(50) {
                if let Some(file) = voice.hear(bar, "", now).or_else(|| voice.tick(now)) {
                    voice.ask(if own_voice { file } else { "another" }, Some(1));
                    voice.plays(now, 5000);
                }
                voice.go_on(now);
                held.extend(voice.holds().map(|down| (now, down)));
            }
            held
        };
        assert_eq!(recording(&format!("Korun: {}", dialogue(HINTED).1)), Some(FILE));
        let held = play(HINTED, true);
        let [(down, true), (up, false)] = held[..] else { panic!("{held:?}") };
        assert!((14_400..15_000).contains(&down) && up == down + 200, "{held:?}");
        assert!(play(HINTED, false).is_empty(), "the voice of another line");
        assert!(play(REAL, true).is_empty(), "this line goes on by itself");
        assert!(play(&HINTED.replace("to continue", "to select"), true).is_empty());
        assert!(play(&HINTED.replace(" to continue", " to continue, 1. to select"), true).is_empty());
    }

    #[test]
    fn a_line_finds_its_recording_whatever_its_quotes() {
        let line = format!("Aledar: Ha ha, very funny... {SAID}");
        assert_eq!(recording(&line), Some("kingsrecruit-aledar-25"));
        assert_eq!(recording(&line.replace("  ", " ").replace("Ha ha", "\"Ha ha\"")), Some("kingsrecruit-aledar-25"));
        assert_eq!(recording_in_chat(&format!("[2/9] {line}")), Some("kingsrecruit-aledar-25"));
        assert_eq!(recording_in_chat(&line), None);
        assert_eq!(recording("Aledar: Nobody ever said this"), None);
    }

    #[test]
    fn a_typed_line_is_said_once() {
        let line = format!("Ha ha, very funny... {}", SAID.replace("soldier", "Bravo_1"));
        let mut voice = Voice::default();
        let mut said = Vec::new();
        let mut now = 10_000;
        for end in (1..line.len()).step_by(3).chain(std::iter::repeat_n(line.len(), 40)) {
            now += 50;
            said.extend(voice.hear(&boxed(Some("Aledar"), &line[..end]), "Bravo_1", now));
            said.extend(voice.tick(now));
        }
        assert_eq!(said, ["kingsrecruit-aledar-25"]);
        assert_eq!(voice.hear("\u{E060}\u{CFFFF}", "Bravo_1", now + 50), None);
    }

    #[test]
    fn a_short_line_waits_until_it_is_whole() {
        let mut voice = Voice::default();
        let agh = boxed(Some("Caravan Driver"), "Agh!");
        assert_eq!(voice.hear(&boxed(Some("Caravan Driver"), "Ag"), "", 9000), None);
        for i in 0..7 {
            assert_eq!(voice.hear(&agh, "", 9050 + i * 50), None);
        }
        assert_eq!(voice.tick(9100), None);
        assert_eq!(voice.tick(9400), Some("kingsrecruit-caravandriver-1"));
        assert_eq!(voice.tick(9500), None);
    }

    #[test]
    fn a_voice_comes_from_its_speaker() {
        assert_eq!(speaker_in_chat("[2/9] Aledar: Hello: you"), Some("Aledar"));
        assert!(is_name_of("§dAledar\n§7NPC", "Aledar") && !is_name_of("Aledar's Horse", "Aledar"));
        assert_eq!(placed([3.0, 1.0, 0.0], [0.0; 3]), [3.0, 1.0, 0.0]);
        assert_eq!(placed([0.0, 0.0, 20.0], [0.0, 0.0, 6.0]), [0.0, 0.0, 13.0]);
        let sound = Sound { samples: vec![100, 300, -4, 0], rate: 48_000, channels: 2 }.single();
        assert_eq!((sound.samples, sound.channels), (vec![200, -2], 1));
    }

    #[test]
    fn only_a_sound_is_decoded() {
        assert!(decoded(&HttpOutcome::Response { status: 200, body: b"<html>".to_vec() }).is_none());
    }
}
