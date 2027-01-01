//! `CompletionVisitor`, `FormattingVisitor` and `AutoComplete`.

use crate::lang::{self, Expression};
use crate::range::TokenRange;
use crate::types::{CompletionSuggestion, SearchableType};

/// `CompletionVisitor`: the spans a suggestion can replace.
#[derive(Default)]
pub struct Completion {
    tokens: Vec<TokenRange>,
    last: usize,
}

impl Completion {
    pub fn accept(&mut self, search: &str) {
        self.tokens.clear();
        self.last = 0;
        if let Some(expr) = lang::parse(search) {
            self.visit(&expr);
            self.reduce();
        }
    }

    pub fn range_at(&self, position: usize) -> TokenRange {
        self.tokens.iter().find(|r| r.contains(position)).cloned().unwrap_or_else(|| TokenRange::between(0, 0))
    }

    fn push(&mut self, length: usize) -> TokenRange {
        let range = TokenRange::between(self.last, self.last + length);
        self.last = range.end;
        range
    }

    fn add(&mut self, range: TokenRange) -> TokenRange {
        self.tokens.push(range.recalculate());
        range
    }

    fn visit(&mut self, expr: &Expression) -> TokenRange {
        match expr {
            Expression::Grouping { left, right } => {
                let left = self.visit(left);
                self.push(1);
                let right = self.visit(right);
                TokenRange::encompassing(&left, &right)
            }
            Expression::Component { left, right } => {
                let left = self.visit(left);
                let colon = self.push(1);
                self.add(colon);
                let right = self.visit(right);
                self.add(TokenRange::encompassing(&left, &right))
            }
            Expression::Literal { display, .. } => {
                let range = self.push(display.chars().count());
                self.add(range)
            }
            Expression::Paired { first, second } => {
                let first = self.visit(first);
                let first = self.add(first);
                let second = self.visit(second);
                let second = self.add(second);
                self.add(TokenRange::encompassing(&first, &second))
            }
        }
    }

    /// `reduceTokens`: from the end, a span takes in the earlier ones it covers.
    fn reduce(&mut self) {
        let mut at = self.tokens.len();
        let mut last: Option<usize> = None;
        while at > 0 {
            at -= 1;
            match last {
                Some(l) if self.tokens[l].covers(&self.tokens[at]) => {
                    let previous = self.tokens.remove(at);
                    self.tokens[l - 1].add_range(previous);
                    last = Some(l - 1);
                }
                _ => last = Some(at),
            }
        }
    }
}

/// `FormattingConstants`
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Style {
    Plain,
    /// Red, underlined.
    Invalid,
    Key,
    Term,
}

impl Style {
    /// The text colour; `Plain` keeps the box's own.
    pub fn color(self) -> Option<u32> {
        match self {
            Self::Plain => None,
            Self::Invalid => Some(0xFF0000),
            Self::Key => Some(0x669BBC),
            Self::Term => Some(0xEECC77),
        }
    }
}

#[derive(Clone, Copy)]
struct Context {
    key: bool,
    style: Style,
    valid: bool,
}

/// `FormattingVisitor`: the colours of the box's text.
#[derive(Default)]
pub struct Highlighter {
    tokens: Vec<(TokenRange, Style)>,
    last: usize,
}

impl Highlighter {
    pub fn accept<T: 'static>(&mut self, ty: &SearchableType<T>, search: &str) {
        self.tokens.clear();
        self.last = 0;
        if let Some(expr) = lang::parse(search) {
            self.visit(&|key| ty.has_component(key), &expr, Context { key: false, style: Style::Plain, valid: true });
        }
    }

    fn push(&mut self, length: usize, style: Style) -> TokenRange {
        let range = TokenRange::between(self.last, self.last + length);
        self.last = range.end;
        self.tokens.push((range.clone(), style));
        range
    }

    fn visit(&mut self, known: &dyn Fn(&str) -> bool, expr: &Expression, context: Context) -> TokenRange {
        match expr {
            Expression::Grouping { left, right } => {
                let left = self.visit(known, left, context);
                self.push(1, context.style);
                let right = self.visit(known, right, context);
                TokenRange::encompassing(&left, &right)
            }
            Expression::Component { left, right } => {
                let valid = context.valid
                    && matches!(**left, Expression::Literal { .. })
                    && matches!(**right, Expression::Literal { .. });
                let pick = |style| if valid { style } else { Style::Invalid };
                let left = self.visit(known, left, Context { key: true, style: pick(Style::Key), valid });
                self.push(1, if valid { context.style } else { Style::Invalid });
                let right = self.visit(known, right, Context { key: false, style: pick(Style::Term), valid });
                TokenRange::encompassing(&left, &right)
            }
            Expression::Literal { value, display } => {
                let style = if !context.valid || (context.key && !known(value)) { Style::Invalid } else { context.style };
                self.push(display.chars().count(), style)
            }
            Expression::Paired { first, second } => {
                let first = self.visit(known, first, context);
                let second = self.visit(known, second, context);
                TokenRange::encompassing(&first, &second)
            }
        }
    }

    /// `format(currentString, offset)`: the shown part of the value, which starts at `offset`.
    pub fn format(&self, current: &str, offset: usize) -> Vec<(String, Style)> {
        let chars: Vec<char> = current.chars().collect();
        let slice = |from: usize, to: usize| chars[from..to.max(from)].iter().collect::<String>();
        let mut out = Vec::new();
        let mut index = 0;
        for (range, style) in &self.tokens {
            let from = range.start.saturating_sub(offset);
            if from >= chars.len() {
                break;
            }
            let to = range.end.saturating_sub(offset).min(chars.len());
            if to > 0 {
                out.push((slice(index, from), *style));
                out.push((slice(from, to), *style));
                index = to;
            }
        }
        out.push((slice(index, chars.len()), Style::Plain));
        out.retain(|(text, _)| !text.is_empty());
        out
    }
}

/// One suggestion to draw: a fill, then the text at `x + 2, y + 1` with a shadow.
pub struct Row<'a> {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
    pub fill: u32,
    pub text: &'a str,
    pub color: u32,
}

const MAX_SUGGESTIONS: i32 = 7;

/// `AutoComplete`: the list under the box. Its box must be focused for any of the calls that
/// take the pointer, and for [`Self::rows`].
pub struct AutoComplete {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    row_height: i32,
    suggestions: Vec<CompletionSuggestion>,
    offset: i32,
    selected: i32,
    mouse: (f64, f64),
    cursor: Option<usize>,
}

impl AutoComplete {
    /// `row_height` is the font's line height plus 2.
    pub fn new(x: i32, y: i32, width: i32, row_height: i32) -> Self {
        Self { x, y, width, row_height, suggestions: Vec::new(), offset: 0, selected: -1, mouse: (0.0, 0.0), cursor: None }
    }

    /// The responder: new suggestions when the cursor moved since the last change.
    pub fn accept<T: 'static>(
        &mut self,
        ty: &SearchableType<T>,
        completion: &Completion,
        entries: &[T],
        value: &str,
        position: usize,
    ) {
        if self.cursor != Some(position) {
            self.offset = 0;
            self.selected = 0;
            self.suggestions = ty.suggestions(entries, value, position, &completion.range_at(position));
        }
        self.cursor = Some(position);
    }

    fn shown(&self) -> i32 {
        MAX_SUGGESTIONS.min(self.suggestions.len() as i32)
    }

    fn overflow(&self) -> i32 {
        (self.suggestions.len() as i32 - MAX_SUGGESTIONS).max(0)
    }

    pub fn is_mouse_over(&self, x: f64, y: f64) -> bool {
        x >= f64::from(self.x)
            && x < f64::from(self.x + self.width)
            && y >= f64::from(self.y)
            && y < f64::from(self.y + self.row_height * self.shown())
    }

    /// `over_box`: the pointer is on the edit box.
    pub fn mouse_scrolled(&mut self, x: f64, y: f64, delta: f64, over_box: bool) -> bool {
        if !self.is_mouse_over(x, y) && !over_box {
            return false;
        }
        self.offset = (f64::from(self.offset) - delta).clamp(0.0, f64::from(self.overflow())) as i32;
        self.mouse = (0.0, 0.0);
        true
    }

    /// A left click: `Some` when it was on the list, with what to insert.
    pub fn mouse_clicked(&mut self, x: f64, y: f64) -> Option<Option<CompletionSuggestion>> {
        if !self.is_mouse_over(x, y) {
            return None;
        }
        self.hover(x, y);
        Some(if self.selected != -1 { self.chosen() } else { None })
    }

    /// `insertSuggestion`: delete its range from the box, then insert [`CompletionSuggestion::to_insert`].
    pub fn chosen(&self) -> Option<CompletionSuggestion> {
        usize::try_from(self.offset + self.selected).ok().and_then(|i| self.suggestions.get(i)).cloned()
    }

    fn hover(&mut self, x: f64, y: f64) {
        if self.mouse == (x, y) {
            return;
        }
        self.selected = -1;
        if self.is_mouse_over(x, y) {
            self.selected = ((y - f64::from(self.y)) / f64::from(self.row_height)) as i32;
        }
    }

    pub fn rows(&mut self, mouse_x: i32, mouse_y: i32) -> Vec<Row<'_>> {
        let (mx, my) = (f64::from(mouse_x), f64::from(mouse_y));
        self.hover(mx, my);
        self.mouse = (mx, my);
        let end = (self.offset + MAX_SUGGESTIONS).min(self.suggestions.len() as i32);
        (self.offset..end)
            .map(|i| {
                let hovered = self.selected != -1 && self.offset + self.selected == i;
                Row {
                    x: self.x,
                    y: self.y + self.row_height * (i - self.offset),
                    width: self.width,
                    height: self.row_height,
                    fill: if hovered { 0xE011_1111 } else { 0xE000_0000 },
                    text: &self.suggestions[i as usize].display,
                    color: if hovered { 0xFFFF_FF55 } else { 0xFFFF_FFFF },
                }
            })
            .collect()
    }

    /// Up is -1, down 1, page up and down the whole list.
    pub fn scroll(&mut self, amount: i32) {
        let item = self.offset + (self.selected + amount).clamp(0, (self.shown() - 1).max(0));
        let half = MAX_SUGGESTIONS / 2;
        if item < self.offset + half {
            self.offset = (item - half).max(0);
        } else if item > self.offset + half {
            self.offset = (item - half).min(self.overflow());
        }
        self.selected = item - self.offset;
    }

    pub fn page(&mut self, down: bool) {
        self.scroll(if down { MAX_SUGGESTIONS } else { -MAX_SUGGESTIONS });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::SearchableComponent;

    fn ty() -> SearchableType<(&'static str, &'static str)> {
        SearchableType::default()
            .component(SearchableComponent::new("category", |e: &(&str, &str)| Some(e.0.to_owned())))
            .default_component(SearchableComponent::new("name", |e: &(&str, &str)| Some(e.1.to_owned())))
    }

    const ENTRIES: [(&str, &str); 3] = [("Movement", "Jump"), ("Movement", "Sneak"), ("Gameplay", "Drop Item")];

    fn found(search: &str) -> Vec<&str> {
        ENTRIES.iter().filter(|e| ty().matches(e, search)).map(|e| e.1).collect()
    }

    #[test]
    fn filters_by_name_key_and_both() {
        assert_eq!(found(""), ["Jump", "Sneak", "Drop Item"]);
        assert_eq!(found("ju"), ["Jump"]);
        assert_eq!(found("category:move"), ["Jump", "Sneak"]);
        assert_eq!(found("category:move sn"), ["Sneak"]);
        assert_eq!(found("\"drop it\""), ["Drop Item"]);
        assert_eq!(found("unknown:x"), ["Jump", "Sneak", "Drop Item"]);
    }

    fn suggest(search: &str, position: usize) -> Vec<String> {
        let mut completion = Completion::default();
        completion.accept(search);
        let found = ty().suggestions(&ENTRIES, search, position, &completion.range_at(position));
        found.iter().map(|s| s.replace_in(search)).collect()
    }

    #[test]
    fn suggests_keys_then_terms() {
        assert_eq!(suggest("", 0), ["category:", "name:"]);
        assert_eq!(suggest("cat", 3), ["category:"]);
        assert_eq!(suggest("category:", 9), ["category:Gameplay ", "category:Movement "]);
        assert_eq!(suggest("category:Mo", 11), ["category:Movement "]);
        assert_eq!(suggest("name:D", 6), ["name:\"Drop Item\" "]);
        assert_eq!(suggest("jump cat", 8), ["jump category:"]);
    }

    #[test]
    fn colours_keys_terms_and_mistakes() {
        let mut h = Highlighter::default();
        h.accept(&ty(), "category:Mo x");
        let parts: Vec<(String, Style)> = h.format("category:Mo x", 0);
        assert_eq!(parts[0], ("category".to_owned(), Style::Key));
        assert_eq!(parts[2], ("Mo".to_owned(), Style::Term));
        h.accept(&ty(), "nope:x");
        assert_eq!(h.format("nope:x", 0)[0].1, Style::Invalid);
    }
}
