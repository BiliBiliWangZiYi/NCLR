//! `api/SearchableType`, `SearchableComponent`, `context/*` and `CompletionSuggestion`.

use crate::lang::{self, Expression};
use crate::range::TokenRange;

type ToText<T> = Box<dyn Fn(&T) -> Option<String>>;
type Filter<T> = Box<dyn Fn(&T, &str) -> bool>;

/// `SearchablesConstants.VALID_SUGGESTION`: not all three kinds of quote.
pub fn valid_suggestion(s: &str) -> bool {
    ['\'', '"', '`'].iter().filter(|q| s.contains(**q)).count() < 3
}

/// `SearchablesConstants.QUOTE`
pub fn quote(s: &str) -> String {
    if !s.contains(['\'', '"', '`', ' ']) {
        return s.to_owned();
    }
    let mut q = '"';
    while s.contains(q) {
        q = if q == '"' { '\'' } else { '`' };
        if q == '`' {
            break;
        }
    }
    format!("{q}{s}{q}")
}

fn starts_with_ignore_case(s: &str, prefix: &str) -> bool {
    let mut chars = s.chars().flat_map(char::to_lowercase);
    prefix.chars().flat_map(char::to_lowercase).all(|p| chars.next() == Some(p))
}

pub fn contains_ignore_case(s: &str, part: &str) -> bool {
    s.to_lowercase().contains(&part.to_lowercase())
}

pub struct SearchableComponent<T> {
    pub key: String,
    to_string: ToText<T>,
    filter: Filter<T>,
}

impl<T: 'static> SearchableComponent<T> {
    /// `create(key, toString, filter)`
    pub fn with_filter(
        key: &str,
        to_string: impl Fn(&T) -> Option<String> + 'static,
        filter: impl Fn(&T, &str) -> bool + 'static,
    ) -> Self {
        Self {
            key: key.to_owned(),
            to_string: Box::new(move |t| to_string(t).filter(|s| valid_suggestion(s))),
            filter: Box::new(filter),
        }
    }

    /// `create(key, toString)`: matches what contains the search.
    pub fn new(key: &str, to_string: impl Fn(&T) -> Option<String> + Clone + 'static) -> Self {
        let text = to_string.clone();
        Self::with_filter(key, to_string, move |t, search| text(t).is_some_and(|s| contains_ignore_case(&s, search)))
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CompletionSuggestion {
    pub suggestion: String,
    pub display: String,
    pub suffix: String,
    pub replacement: TokenRange,
}

impl CompletionSuggestion {
    pub fn to_insert(&self) -> String {
        format!("{}{}", self.suggestion, self.suffix)
    }

    pub fn replace_in(&self, into: &str) -> String {
        self.replacement.replace(into, &self.to_insert())
    }
}

/// `SearchComponent` and `SearchLiteral`.
enum Predicate {
    Component(String, String),
    Literal(String),
}

/// `ContextVisitor`
fn visit(expr: &Expression, out: &mut Vec<Predicate>) {
    match expr {
        Expression::Grouping { left, right } => {
            visit(left, out);
            visit(right, out);
        }
        Expression::Component { left, right } => {
            if let (Expression::Literal { value: key, .. }, Expression::Literal { value, .. }) = (&**left, &**right) {
                out.push(Predicate::Component(key.clone(), value.clone()));
            }
        }
        Expression::Literal { value, .. } => out.push(Predicate::Literal(value.clone())),
        Expression::Paired { first, second } => {
            visit(first, out);
            visit(second, out);
        }
    }
}

pub struct SearchableType<T> {
    components: Vec<SearchableComponent<T>>,
    default: Option<usize>,
}

impl<T: 'static> Default for SearchableType<T> {
    fn default() -> Self {
        Self { components: Vec::new(), default: None }
    }
}

impl<T: 'static> SearchableType<T> {
    pub fn component(mut self, component: SearchableComponent<T>) -> Self {
        self.components.push(component);
        self
    }

    pub fn default_component(mut self, component: SearchableComponent<T>) -> Self {
        assert!(self.default.is_none(), "Cannot mark multiple components as a default component!");
        self.default = Some(self.components.len());
        self.components.push(component);
        self
    }

    pub fn has_component(&self, key: &str) -> bool {
        self.find(key).is_some()
    }

    fn find(&self, key: &str) -> Option<&SearchableComponent<T>> {
        self.components.iter().find(|c| c.key == key)
    }

    /// `filterEntries`
    pub fn matches(&self, entry: &T, search: &str) -> bool {
        let mut predicates = Vec::new();
        if let Some(expr) = lang::parse(search) {
            visit(&expr, &mut predicates);
        }
        predicates.iter().all(|p| match p {
            Predicate::Component(key, value) => self.find(key).is_none_or(|c| (c.filter)(entry, value)),
            Predicate::Literal(value) => self.default.is_none_or(|d| (self.components[d].filter)(entry, value)),
        })
    }

    /// `getSuggestionsFor`
    pub fn suggestions(
        &self,
        entries: &[T],
        current: &str,
        position: usize,
        replacement: &TokenRange,
    ) -> Vec<CompletionSuggestion> {
        if !replacement.contains(position) {
            return Vec::new();
        }
        let from = replacement.range_at_position(position).substring(current, position);
        let simple = TokenRange::between(replacement.start, replacement.end);
        let key = || replacement.subs.first().map(|r| r.substring(current, r.end)).unwrap_or_default();
        match replacement.range_index_at_position(position) {
            0 => self.component_suggestions(&from, simple),
            1 => self.term_suggestions(entries, &key(), "", simple),
            2 => self.term_suggestions(entries, &key(), &from, simple),
            _ => Vec::new(),
        }
    }

    fn component_suggestions(&self, name: &str, replacement: TokenRange) -> Vec<CompletionSuggestion> {
        let mut keys: Vec<&str> =
            self.components.iter().map(|c| c.key.as_str()).filter(|k| starts_with_ignore_case(k, name)).collect();
        keys.sort_unstable();
        keys.dedup();
        keys.into_iter()
            .map(|k| CompletionSuggestion {
                suggestion: k.to_owned(),
                display: k.to_owned(),
                suffix: ":".to_owned(),
                replacement: replacement.clone(),
            })
            .collect()
    }

    fn term_suggestions(
        &self,
        entries: &[T],
        key: &str,
        current: &str,
        replacement: TokenRange,
    ) -> Vec<CompletionSuggestion> {
        let Some(component) = self.find(key) else { return Vec::new() };
        let term = current.strip_prefix(['`', '\'', '"']).unwrap_or(current);
        let mut terms: Vec<String> = entries
            .iter()
            .filter_map(|e| (component.to_string)(e))
            .filter(|s| starts_with_ignore_case(s, term))
            .collect();
        terms.sort();
        terms.dedup();
        terms
            .into_iter()
            .map(|t| {
                let quoted = quote(&t);
                CompletionSuggestion {
                    suggestion: format!("{key}:{quoted}"),
                    display: quoted,
                    suffix: " ".to_owned(),
                    replacement: replacement.clone(),
                }
            })
            .collect()
    }
}
