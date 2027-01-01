//! Indents.

use super::*;

// Indents -----------------------------------------------------------------------------------------------

/// How many levels in each line belongs, or None for one that is inside a long string or comment.
pub(super) fn indents(src: &[u8]) -> Vec<Option<usize>> {
    let (tokens, comments) = lex(src, &mut Vec::new());
    let starts: Vec<usize> = std::iter::once(0).chain(src.iter().enumerate().filter(|b| *b.1 == b'\n').map(|b| b.0 + 1)).collect();
    let line_of = |at: usize| starts.partition_point(|&s| s <= at) - 1;
    let mut frozen = vec![false; starts.len()];
    for (from, to) in comments.iter().copied().chain(tokens.iter().filter(|t| t.kind == Kind::Str).map(|t| (t.start, t.end))) {
        for f in &mut frozen[line_of(from) + 1..=line_of(to.max(from + 1) - 1).max(line_of(from))] {
            *f = true;
        }
    }
    let mut out = Vec::with_capacity(starts.len());
    // The lines of what's open: things opened by the same line are one level.
    let mut open: Vec<(usize, u8)> = Vec::new();
    let mut n = 0usize;
    const JOINS: [&[u8]; 18] =
        [b"and", b"or", b"..", b"+", b"-", b"*", b"/", b"%", b"^", b"==", b"~=", b"<", b">", b"<=", b">=", b"=", b"not", b","];
    for line in 0..starts.len() {
        let end = starts.get(line + 1).copied().unwrap_or(usize::MAX);
        let mut leading = true;
        let mut level = None;
        let count = |open: &[(usize, u8)]| {
            let mut lines: Vec<usize> = open.iter().map(|o| o.0).collect();
            lines.dedup();
            lines.len()
        };
        let before = n.checked_sub(1).map(|n| &src[tokens[n].start..tokens[n].end]).unwrap_or_default();
        let in_table = open.last().is_some_and(|o| o.1 != b'd');
        let here = &src[tokens[n].start..tokens[n].end];
        let goes_on = tokens[n].start < end
            && tokens[n].kind != Kind::Eof
            && (JOINS.contains(&before) && !(in_table && before == b",") || JOINS[..15].contains(&here) && here != b"-");
        while n < tokens.len() && tokens[n].kind != Kind::Eof && tokens[n].start < end {
            let t = tokens[n];
            let word: &[u8] = if t.kind == Kind::Str { b"" } else { &src[t.start..t.end] };
            let closes = matches!(word, b"end" | b"until" | b"}" | b")" | b"]" | b"else" | b"elseif");
            if closes {
                open.pop();
            } else if leading {
                level = Some(count(&open));
                leading = false;
            }
            match word {
                b"then" | b"do" | b"repeat" | b"function" | b"else" => {
                    if leading {
                        level = Some(count(&open));
                        leading = false;
                    }
                    open.push((line, b'd'));
                }
                b"{" | b"(" | b"[" => open.push((line, word[0])),
                _ => {}
            }
            n += 1;
        }
        let level = level.unwrap_or_else(|| count(&open)) + usize::from(goes_on);
        out.push((!frozen[line]).then_some(level));
    }
    out
}

pub(super) fn formatted(src: &[u8], unit: &[u8]) -> Vec<u8> {
    let levels = indents(src);
    let mut out = Vec::with_capacity(src.len());
    for (i, line) in src.split(|&b| b == b'\n').enumerate() {
        if i > 0 {
            out.push(b'\n');
        }
        let Some(level) = levels[i] else {
            out.extend(line);
            continue;
        };
        let text = line.trim_ascii_start();
        if !text.is_empty() {
            for _ in 0..level {
                out.extend(unit);
            }
        }
        // The spaces at the end of a line that a long string starts in are the string's.
        out.extend(if levels.get(i + 1) == Some(&None) { text } else { text.trim_ascii_end() });
    }
    out
}
