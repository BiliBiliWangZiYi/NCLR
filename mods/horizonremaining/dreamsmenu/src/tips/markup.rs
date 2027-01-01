// Dreams Menu for Horizon (unofficial port). Original mod by MrDmCreeepeR. All Rights Reserved. See LICENSE.
//! Tips have **strong** words in them: finds those and breaks the text into lines.

/// Words that look the same.
#[derive(Clone, Debug, PartialEq)]
pub struct Run {
    pub text: String,
    pub strong: bool,
}

/// The text in pieces, every other one strong; a last `**` with no partner stays as it is.
fn parse(source: &str) -> Vec<Run> {
    let mut parts: Vec<String> = source.split("**").map(str::to_owned).collect();
    if parts.len() % 2 == 0 {
        let rest = parts.pop().unwrap_or_default();
        if let Some(last) = parts.last_mut() {
            *last += "**";
            *last += &rest;
        }
    }
    let runs = parts.into_iter().enumerate().map(|(i, text)| Run { text, strong: i % 2 == 1 });
    runs.filter(|run| !run.text.is_empty()).collect()
}

fn add(line: &mut Vec<Run>, text: &str, strong: bool) {
    match line.last_mut().filter(|last| last.strong == strong) {
        Some(last) => last.text += text,
        None => line.push(Run { text: text.to_owned(), strong }),
    }
}

/// Cuts a paragraph into words, each with the spaces before it. A word may be strong in part.
fn words(runs: &[Run]) -> Vec<[Vec<Run>; 2]> {
    let mut out: Vec<[Vec<Run>; 2]> = Vec::new();
    let mut in_word = false;
    for (c, strong) in runs.iter().flat_map(|run| run.text.chars().map(|c| (c, run.strong))) {
        if out.is_empty() || c == ' ' && in_word {
            out.push([Vec::new(), Vec::new()]);
        }
        in_word = c != ' ';
        if let Some(word) = out.last_mut() {
            add(&mut word[usize::from(in_word)], c.encode_utf8(&mut [0; 4]), strong);
        }
    }
    out
}

/// The text's lines, none wider than `limit` as `width` measures it.
pub fn wrap(source: &str, limit: f32, width: impl Fn(&str, bool) -> f32) -> Vec<Vec<Run>> {
    let whole = |runs: &[Run]| runs.iter().map(|run| width(&run.text, run.strong)).sum::<f32>();
    let mut paragraphs = vec![Vec::new()];
    for run in parse(source) {
        for (i, text) in run.text.split('\n').enumerate() {
            if i > 0 {
                paragraphs.push(Vec::new());
            }
            if let Some(paragraph) = paragraphs.last_mut() {
                add(paragraph, text, run.strong);
            }
        }
    }
    let mut lines = Vec::new();
    for paragraph in paragraphs {
        let (mut line, mut used) = (Vec::new(), 0.0);
        for [spaces, word] in words(&paragraph) {
            let wide = whole(&word);
            if !line.is_empty() && used + whole(&spaces) + wide > limit {
                lines.push(std::mem::take(&mut line));
                used = 0.0;
            } else if !line.is_empty() {
                spaces.iter().for_each(|run| add(&mut line, &run.text, run.strong));
                used += whole(&spaces);
            }
            if wide <= limit {
                word.iter().for_each(|run| add(&mut line, &run.text, run.strong));
                used += wide;
                continue;
            }
            // A word longer than a line, or words with no spaces between them.
            for (c, strong) in word.iter().flat_map(|run| run.text.chars().map(|c| (c, run.strong))) {
                let mut bytes = [0; 4];
                let text = c.encode_utf8(&mut bytes);
                let wide = width(text, strong);
                if used + wide > limit && !line.is_empty() {
                    lines.push(std::mem::take(&mut line));
                    used = 0.0;
                }
                add(&mut line, text, strong);
                used += wide;
            }
        }
        lines.push(line);
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shown(source: &str, limit: f32) -> Vec<String> {
        let lines = wrap(source, limit, |text, strong| text.chars().count() as f32 * if strong { 2.0 } else { 1.0 });
        let run = |run: &Run| if run.strong { run.text.to_uppercase() } else { run.text.clone() };
        lines.iter().map(|line| line.iter().map(run).collect()).collect()
    }

    #[test]
    fn strong_words_are_found() {
        assert_eq!(shown("you **can** too", 99.0), ["you CAN too"]);
        assert_eq!(shown("a**b", 99.0), ["a**b"]);
        assert_eq!(shown("", 99.0), [""]);
    }

    #[test]
    fn lines_break_between_words() {
        assert_eq!(shown("one two three", 7.0), ["one two", "three"]);
        assert_eq!(shown("one **two** three", 9.0), ["one ", "TWO", "three"].map(str::trim_end));
        assert_eq!(shown("abcdefgh ij", 5.0), ["abcde", "fgh", "ij"]);
        assert_eq!(shown("a\nb", 5.0), ["a", "b"]);
        assert_eq!(shown("**ab**c d", 5.0), ["ABc", "d"]);
    }
}
