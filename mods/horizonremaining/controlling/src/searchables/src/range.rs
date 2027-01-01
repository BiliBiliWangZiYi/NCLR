//! `api/TokenRange`: a span of the search with the spans inside it, kept in the order of their
//! starts, one per start (the Java `TreeSet` compares starts only).

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TokenRange {
    pub start: usize,
    pub end: usize,
    pub subs: Vec<TokenRange>,
}

impl TokenRange {
    pub fn between(start: usize, end: usize) -> Self {
        Self { start, end, subs: Vec::new() }
    }

    pub fn encompassing(first: &Self, second: &Self) -> Self {
        Self::between(first.start.min(second.start), first.end.max(second.end))
    }

    pub fn add_range(&mut self, range: Self) {
        if let Err(at) = self.subs.binary_search_by_key(&range.start, |s| s.start) {
            self.subs.insert(at, range);
        }
    }

    pub fn contains(&self, position: usize) -> bool {
        self.start <= position && position <= self.end
    }

    pub fn covers(&self, other: &Self) -> bool {
        self.start <= other.start && other.end <= self.end
    }

    pub fn is_empty(&self) -> bool {
        self.start == self.end
    }

    pub fn range_at_position(&self, position: usize) -> &Self {
        self.subs.iter().find(|s| s.contains(position)).unwrap_or(self)
    }

    /// Only for a position this range contains.
    pub fn range_index_at_position(&self, position: usize) -> usize {
        self.subs.iter().take_while(|s| !s.contains(position)).count()
    }

    /// `substring(of)`, and `substring(of, end)` with another end.
    pub fn substring(&self, of: &str, end: usize) -> String {
        of.chars().skip(self.start).take(end.saturating_sub(self.start)).collect()
    }

    pub fn delete(&self, from: &str) -> String {
        from.chars().enumerate().filter(|(i, _)| *i < self.start || *i >= self.end).map(|(_, c)| c).collect()
    }

    pub fn replace(&self, into: &str, insert: &str) -> String {
        let mut chars: Vec<char> = self.delete(into).chars().collect();
        let at = self.start.min(chars.len());
        chars.splice(at..at, insert.chars());
        chars.into_iter().collect()
    }

    pub fn recalculate(&self) -> Self {
        // `min`/`max` by end: the first of equals for the minimum, the last for the maximum.
        let (Some(first), Some(last)) = (self.subs.iter().min_by_key(|s| s.end), self.subs.iter().max_by_key(|s| s.end))
        else {
            return self.clone();
        };
        Self { start: first.start, end: last.end, subs: self.subs.clone() }
    }
}
