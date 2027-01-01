//! The popups the player asks for with `/hql notif`: what each says, and when.

use crate::ui::World;

const FILE: &str = "reminders.txt";
/// The longest wait, in seconds, and how many may wait at once.
const LONGEST: u64 = 7 * 86_400;
const MOST: usize = 50;

#[derive(Clone, Debug, PartialEq)]
pub struct Reminder {
    /// When it shows, in seconds since 1970.
    pub at: u64,
    pub title: String,
    pub line: String,
}
#[derive(Debug, PartialEq)]
pub enum Order {
    Help,
    /// What waits, and nothing waits any more.
    List,
    Clear,
    /// A title, a line, and after how many seconds.
    Add(String, String, u64),
}
/// The seconds of "90s", "5m" or "1h30m".
pub fn delay(text: &str) -> Option<u64> {
    let (mut total, mut digits) = (0u64, String::new());
    for c in text.to_lowercase().chars() {
        if c.is_ascii_digit() {
            digits.push(c);
            continue;
        }
        let unit = match c {
            's' => 1,
            'm' => 60,
            'h' => 3600,
            _ => return None,
        };
        total = total.checked_add(std::mem::take(&mut digits).parse::<u64>().ok()?.checked_mul(unit)?)?;
    }
    (digits.is_empty() && !text.is_empty() && total <= LONGEST).then_some(total)
}
/// The words of a command, those between quotes or brackets as one.
fn words(text: &str) -> Vec<String> {
    let (mut all, mut left) = (Vec::new(), text.trim());
    while let Some(first) = left.chars().next() {
        let close = match first {
            '"' => Some('"'),
            '[' => Some(']'),
            '\u{ab}' => Some('\u{bb}'),
            _ => None,
        };
        let inside = close.and_then(|close| left[first.len_utf8()..].split_once(close));
        let (word, rest) = inside.unwrap_or_else(|| left.split_once(char::is_whitespace).unwrap_or((left, "")));
        all.push(word.trim().replace('\u{a7}', ""));
        left = rest.trim_start();
    }
    all
}
/// What `/hql notif ...` asks for; `None` for another command.
pub fn order(command: &str) -> Option<Order> {
    let command = command.trim().trim_start_matches('/');
    let (first, rest) = command.split_once(char::is_whitespace)?;
    let rest = rest.trim_start();
    let (second, rest) = rest.split_once(char::is_whitespace).unwrap_or((rest, ""));
    if !first.eq_ignore_ascii_case("hql") || !["notif", "notify"].iter().any(|w| second.eq_ignore_ascii_case(w)) {
        return None;
    }
    let mut words = words(rest);
    if let [only] = &words[..] {
        return Some(match only.to_lowercase().as_str() {
            "list" => Order::List,
            "clear" => Order::Clear,
            _ => Order::Help,
        });
    }
    let Some(seconds) = words.pop().and_then(|w| delay(&w)) else { return Some(Order::Help) };
    let title = words.remove(0);
    Some(if title.is_empty() { Order::Help } else { Order::Add(title, words.join(" "), seconds) })
}

#[derive(Default)]
pub struct Reminders {
    read: bool,
    all: Vec<Reminder>,
}
impl Reminders {
    fn load(&mut self, world: &dyn World) {
        if std::mem::replace(&mut self.read, true) {
            return;
        }
        let read = |line: &str| {
            let mut parts = line.splitn(3, '\t');
            Some(Reminder { at: parts.next()?.parse().ok()?, title: parts.next()?.to_owned(), line: parts.next()?.to_owned() })
        };
        self.all = world.load(FILE).iter().flat_map(|text| text.lines()).filter_map(read).collect();
    }
    fn save(&self, world: &dyn World) {
        world.keep(FILE, &self.all.iter().map(|r| format!("{}\t{}\t{}\n", r.at, r.title, r.line)).collect::<String>());
    }
    /// Does what the player asks; what to answer, with `\u{a7}` codes.
    pub fn obey(&mut self, world: &dyn World, order: Order, unix: u64) -> Vec<String> {
        self.load(world);
        match order {
            Order::Help => return vec![format!("\u{a7}7{}", world.say("hql.remind.help"))],
            Order::List if self.all.is_empty() => return vec![format!("\u{a7}7{}", world.say("hql.remind.none"))],
            Order::List => return self.all.iter().map(|r| format!("\u{a7}e{}\u{a7}7: {} \u{a7}8({})", r.title, r.line, wait(r.at.saturating_sub(unix)))).collect(),
            Order::Clear => {
                self.all.clear();
                self.save(world);
                return vec![format!("\u{a7}7{}", world.say("hql.remind.clear"))];
            }
            Order::Add(..) if self.all.len() >= MOST => return vec![format!("\u{a7}c{}", world.say("hql.remind.full"))],
            Order::Add(title, line, seconds) => {
                let answer = format!("\u{a7}a{}", world.say("hql.remind.set").replace("{}", &format!("\u{a7}e{title}\u{a7}a")).replace("{t}", &wait(seconds)));
                self.all.push(Reminder { at: unix + seconds, title, line });
                self.all.sort_by_key(|r| r.at);
                self.save(world);
                vec![answer]
            }
        }
    }
    /// Those whose time came.
    pub fn due(&mut self, world: &dyn World, unix: u64) -> Vec<Reminder> {
        self.load(world);
        let now = self.all.iter().take_while(|r| r.at <= unix).count();
        if now == 0 {
            return Vec::new();
        }
        let due = self.all.drain(..now).collect();
        self.save(world);
        due
    }
}
/// "1h 5m", "40s".
pub fn wait(seconds: u64) -> String {
    let parts = [(seconds / 3600, 'h'), (seconds / 60 % 60, 'm'), (seconds % 60, 's')];
    let said: Vec<_> = parts.iter().filter(|p| p.0 > 0).take(2).map(|(n, unit)| format!("{n}{unit}")).collect();
    if said.is_empty() { "0s".into() } else { said.join(" ") }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_command_is_read() {
        let add = |title: &str, line: &str, seconds| Some(Order::Add(title.into(), line.into(), seconds));
        assert_eq!(order("hql notif Test Va voir le four 5m"), add("Test", "Va voir le four", 300));
        assert_eq!(order("/HQL NOTIF \"Mon titre\" \"Mon texte\" 1h30m"), add("Mon titre", "Mon texte", 5400));
        assert_eq!(order("hql notif [Mon titre] [Mon texte] [45s]"), add("Mon titre", "Mon texte", 45));
        assert_eq!(order("hql notif Four 10m"), add("Four", "", 600));
        assert_eq!([order("hql notif list"), order("hql notif clear"), order("hql notif"), order("hql notif a b"), order("hql notif a b 8d")], [Some(Order::List), Some(Order::Clear), Some(Order::Help), Some(Order::Help), Some(Order::Help)]);
        assert_eq!([order("hql notifs"), order("hql"), order("notif a 5m")], [None, None, None]);
        assert_eq!([delay("90s"), delay("5"), delay("m"), delay(""), delay("99999999999999999999h")], [Some(90), None, None, None, None]);
        assert_eq!([wait(3900), wait(40), wait(0)], ["1h 5m", "40s", "0s"]);
    }
}
