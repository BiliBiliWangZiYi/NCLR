//! `lang/SLScanner`, `lang/SLParser` and the expression types.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TokenType {
    Colon,
    Identifier,
    Str,
    Space,
    Eol,
}

#[derive(Clone, Debug)]
pub struct Token {
    pub ty: TokenType,
    pub lexeme: String,
    pub literal: String,
}

pub fn scan(source: &str) -> Vec<Token> {
    let chars: Vec<char> = source.chars().collect();
    let text = |from: usize, to: usize| chars[from..to].iter().collect::<String>();
    let mut tokens = Vec::new();
    let mut at = 0;
    while at < chars.len() {
        let start = at;
        let c = chars[at];
        at += 1;
        let (ty, literal) = match c {
            ' ' => (TokenType::Space, " ".to_owned()),
            ':' => (TokenType::Colon, ":".to_owned()),
            '"' | '\'' | '`' => {
                while at < chars.len() && chars[at] != c {
                    at += 1;
                }
                if at >= chars.len() {
                    (TokenType::Str, text(start + 1, at))
                } else {
                    at += 1;
                    (TokenType::Str, text(start + 1, at - 1))
                }
            }
            _ => {
                while at < chars.len() && chars[at] != ' ' && chars[at] != ':' {
                    at += 1;
                }
                (TokenType::Identifier, text(start, at))
            }
        };
        tokens.push(Token { ty, lexeme: text(start, at), literal });
    }
    tokens.push(Token { ty: TokenType::Eol, lexeme: String::new(), literal: String::new() });
    tokens
}

#[derive(Clone, Debug)]
pub enum Expression {
    Literal { value: String, display: String },
    Component { left: Box<Expression>, right: Box<Expression> },
    Grouping { left: Box<Expression>, right: Box<Expression> },
    Paired { first: Box<Expression>, second: Box<Expression> },
}

struct Parser {
    tokens: Vec<Token>,
    current: usize,
}

impl Parser {
    fn peek(&self) -> TokenType {
        self.tokens[self.current].ty
    }

    fn at_end(&self) -> bool {
        self.peek() == TokenType::Eol
    }

    fn check(&self, ty: TokenType) -> bool {
        !self.at_end() && self.peek() == ty
    }

    fn advance(&mut self) -> Token {
        if !self.at_end() {
            self.current += 1;
        }
        self.tokens[self.current - 1].clone()
    }

    fn matches(&mut self, ty: TokenType) -> Option<Token> {
        self.check(ty).then(|| self.advance())
    }

    fn expression(&mut self) -> Expression {
        let mut expr = self.literal();
        while self.matches(TokenType::Space).is_some() {
            let right = self.literal();
            expr = Expression::Grouping { left: Box::new(expr), right: Box::new(right) };
        }
        expr
    }

    fn literal(&mut self) -> Expression {
        let leaf = |t: Token| Expression::Literal { value: t.literal, display: t.lexeme };
        if let Some(colon) = self.matches(TokenType::Colon)
            && let Some(identifier) = self.matches(TokenType::Identifier)
        {
            return Expression::Paired { first: Box::new(leaf(colon)), second: Box::new(leaf(identifier)) };
        }
        if let Some(previous) = self.matches(TokenType::Identifier) {
            if self.check(TokenType::Colon) {
                self.advance();
                let right = self.literal();
                return Expression::Component { left: Box::new(leaf(previous)), right: Box::new(right) };
            }
            return leaf(previous);
        }
        if let Some(previous) = self.matches(TokenType::Str) {
            let expr = leaf(previous);
            if !self.check(TokenType::Space) && !self.at_end() {
                let second = self.expression();
                return Expression::Paired { first: Box::new(expr), second: Box::new(second) };
            }
            return expr;
        }
        Expression::Literal { value: String::new(), display: String::new() }
    }
}

/// `StringSearcher.expression`: none for an empty search.
pub fn parse(search: &str) -> Option<Expression> {
    let mut parser = Parser { tokens: scan(search), current: 0 };
    if parser.tokens.len() == 1 {
        return None;
    }
    Some(parser.expression())
}
