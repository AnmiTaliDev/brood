// SPDX-FileCopyrightText: AnmiTaliDev <anmitalidev@nuros.org>
// SPDX-License-Identifier: GPL-3.0

use tower_lsp::lsp_types::{Position, Range};

#[derive(Debug, Clone, PartialEq)]
pub enum TokenKind {
    Var,
    If,
    Else,
    While,
    For,
    Break,
    Continue,
    Proc,
    Return,
    True,
    False,
    Null,
    Len,
    Str,
    Int,
    StringType,
    BoolType,
    Use,
    Assign,
    EqEq,
    Ne,
    Lt,
    Gt,
    Le,
    Ge,
    Plus,
    Minus,
    Star,
    Slash,
    Percent,
    AndAnd,
    OrOr,
    Bang,
    LParen,
    RParen,
    LBrace,
    RBrace,
    LBracket,
    RBracket,
    Semicolon,
    Comma,
    Colon,
    Integer(i64),
    StringLit(String),
    Ident(String),
    Comment(String),
    BlockComment(String),
    DocComment(String),
    Eof,
}

#[derive(Debug, Clone)]
pub struct Token {
    pub kind: TokenKind,
    pub text: String,
    pub range: Range,
}

#[derive(Debug, Clone)]
pub struct LexError {
    pub message: String,
    pub range: Range,
}

pub struct Lexer {
    chars: Vec<char>,
    pos: usize,
    line: u32,
    col: u32,
}

impl Lexer {
    pub fn new(source: &str) -> Self {
        Self {
            chars: source.chars().collect(),
            pos: 0,
            line: 0,
            col: 0,
        }
    }

    fn cur(&self) -> Option<char> {
        self.chars.get(self.pos).copied()
    }

    fn peek(&self) -> Option<char> {
        self.chars.get(self.pos + 1).copied()
    }

    fn advance(&mut self) -> Option<char> {
        let c = self.chars.get(self.pos).copied();
        if let Some(ch) = c {
            self.pos += 1;
            if ch == '\n' {
                self.line += 1;
                self.col = 0;
            } else {
                self.col += 1;
            }
        }
        c
    }

    fn pos_here(&self) -> Position {
        Position::new(self.line, self.col)
    }

    fn range_from(&self, start: Position) -> Range {
        Range::new(start, self.pos_here())
    }

    pub fn tokenize(&mut self) -> (Vec<Token>, Vec<LexError>) {
        let mut tokens = Vec::new();
        let mut errors = Vec::new();

        loop {
            self.skip_whitespace();
            let start = self.pos_here();

            match self.cur() {
                None => {
                    tokens.push(Token {
                        kind: TokenKind::Eof,
                        text: String::new(),
                        range: Range::new(start, start),
                    });
                    break;
                }
                Some('/') => {
                    if self.peek() == Some('/') {
                        self.advance();
                        self.advance();
                        if self.cur() == Some('!') {
                            self.advance();
                            let text = self.read_line();
                            tokens.push(Token {
                                kind: TokenKind::DocComment(text.clone()),
                                text: format!("//!{}", text),
                                range: self.range_from(start),
                            });
                        } else {
                            let text = self.read_line();
                            tokens.push(Token {
                                kind: TokenKind::Comment(text.clone()),
                                text: format!("//{}", text),
                                range: self.range_from(start),
                            });
                        }
                    } else if self.peek() == Some('*') {
                        self.advance();
                        self.advance();
                        match self.read_block_comment() {
                            Ok(text) => {
                                tokens.push(Token {
                                    kind: TokenKind::BlockComment(text.clone()),
                                    text: format!("/*{}*/", text),
                                    range: self.range_from(start),
                                });
                            }
                            Err(msg) => {
                                errors.push(LexError {
                                    message: msg,
                                    range: self.range_from(start),
                                });
                            }
                        }
                    } else {
                        self.advance();
                        tokens.push(Token {
                            kind: TokenKind::Slash,
                            text: "/".to_string(),
                            range: self.range_from(start),
                        });
                    }
                }
                Some('"') => {
                    self.advance();
                    match self.read_string() {
                        Ok(s) => {
                            tokens.push(Token {
                                kind: TokenKind::StringLit(s.clone()),
                                text: format!("\"{}\"", s),
                                range: self.range_from(start),
                            });
                        }
                        Err(msg) => {
                            errors.push(LexError {
                                message: msg,
                                range: self.range_from(start),
                            });
                        }
                    }
                }
                Some(c) if c.is_ascii_digit() => {
                    let (n, text, warn) = self.read_integer();
                    let range = self.range_from(start);
                    if let Some(w) = warn {
                        errors.push(LexError { message: w, range: range.clone() });
                    }
                    tokens.push(Token {
                        kind: TokenKind::Integer(n),
                        text,
                        range,
                    });
                }
                Some(c) if c.is_alphabetic() || c == '_' => {
                    let text = self.read_ident();
                    let kind = keyword_or_ident(&text);
                    tokens.push(Token {
                        kind,
                        text,
                        range: self.range_from(start),
                    });
                }
                Some('=') => {
                    self.advance();
                    if self.cur() == Some('=') {
                        self.advance();
                        tokens.push(Token { kind: TokenKind::EqEq, text: "==".to_string(), range: self.range_from(start) });
                    } else {
                        tokens.push(Token { kind: TokenKind::Assign, text: "=".to_string(), range: self.range_from(start) });
                    }
                }
                Some('!') => {
                    self.advance();
                    if self.cur() == Some('=') {
                        self.advance();
                        tokens.push(Token { kind: TokenKind::Ne, text: "!=".to_string(), range: self.range_from(start) });
                    } else {
                        tokens.push(Token { kind: TokenKind::Bang, text: "!".to_string(), range: self.range_from(start) });
                    }
                }
                Some('<') => {
                    self.advance();
                    if self.cur() == Some('=') {
                        self.advance();
                        tokens.push(Token { kind: TokenKind::Le, text: "<=".to_string(), range: self.range_from(start) });
                    } else {
                        tokens.push(Token { kind: TokenKind::Lt, text: "<".to_string(), range: self.range_from(start) });
                    }
                }
                Some('>') => {
                    self.advance();
                    if self.cur() == Some('=') {
                        self.advance();
                        tokens.push(Token { kind: TokenKind::Ge, text: ">=".to_string(), range: self.range_from(start) });
                    } else {
                        tokens.push(Token { kind: TokenKind::Gt, text: ">".to_string(), range: self.range_from(start) });
                    }
                }
                Some('&') => {
                    self.advance();
                    if self.cur() == Some('&') {
                        self.advance();
                        tokens.push(Token { kind: TokenKind::AndAnd, text: "&&".to_string(), range: self.range_from(start) });
                    } else {
                        errors.push(LexError {
                            message: "Illegal character '&' — did you mean '&&'?".to_string(),
                            range: self.range_from(start),
                        });
                    }
                }
                Some('|') => {
                    self.advance();
                    if self.cur() == Some('|') {
                        self.advance();
                        tokens.push(Token { kind: TokenKind::OrOr, text: "||".to_string(), range: self.range_from(start) });
                    } else {
                        errors.push(LexError {
                            message: "Illegal character '|' — did you mean '||'?".to_string(),
                            range: self.range_from(start),
                        });
                    }
                }
                Some('+') => { self.advance(); tokens.push(Token { kind: TokenKind::Plus, text: "+".to_string(), range: self.range_from(start) }); }
                Some('-') => { self.advance(); tokens.push(Token { kind: TokenKind::Minus, text: "-".to_string(), range: self.range_from(start) }); }
                Some('*') => { self.advance(); tokens.push(Token { kind: TokenKind::Star, text: "*".to_string(), range: self.range_from(start) }); }
                Some('%') => { self.advance(); tokens.push(Token { kind: TokenKind::Percent, text: "%".to_string(), range: self.range_from(start) }); }
                Some('(') => { self.advance(); tokens.push(Token { kind: TokenKind::LParen, text: "(".to_string(), range: self.range_from(start) }); }
                Some(')') => { self.advance(); tokens.push(Token { kind: TokenKind::RParen, text: ")".to_string(), range: self.range_from(start) }); }
                Some('{') => { self.advance(); tokens.push(Token { kind: TokenKind::LBrace, text: "{".to_string(), range: self.range_from(start) }); }
                Some('}') => { self.advance(); tokens.push(Token { kind: TokenKind::RBrace, text: "}".to_string(), range: self.range_from(start) }); }
                Some('[') => { self.advance(); tokens.push(Token { kind: TokenKind::LBracket, text: "[".to_string(), range: self.range_from(start) }); }
                Some(']') => { self.advance(); tokens.push(Token { kind: TokenKind::RBracket, text: "]".to_string(), range: self.range_from(start) }); }
                Some(';') => { self.advance(); tokens.push(Token { kind: TokenKind::Semicolon, text: ";".to_string(), range: self.range_from(start) }); }
                Some(',') => { self.advance(); tokens.push(Token { kind: TokenKind::Comma, text: ",".to_string(), range: self.range_from(start) }); }
                Some(':') => { self.advance(); tokens.push(Token { kind: TokenKind::Colon, text: ":".to_string(), range: self.range_from(start) }); }
                Some(c) => {
                    let ch = c;
                    self.advance();
                    errors.push(LexError {
                        message: format!("Illegal character '{}'", ch),
                        range: self.range_from(start),
                    });
                }
            }
        }

        (tokens, errors)
    }

    fn skip_whitespace(&mut self) {
        while let Some(c) = self.cur() {
            if c.is_whitespace() {
                self.advance();
            } else {
                break;
            }
        }
    }

    fn read_line(&mut self) -> String {
        let mut s = String::new();
        while let Some(c) = self.cur() {
            if c == '\n' {
                break;
            }
            s.push(c);
            self.advance();
        }
        s
    }

    fn read_block_comment(&mut self) -> Result<String, String> {
        let mut s = String::new();
        loop {
            match self.cur() {
                None => return Err("Unterminated block comment".to_string()),
                Some('*') if self.peek() == Some('/') => {
                    self.advance();
                    self.advance();
                    return Ok(s);
                }
                Some(c) => {
                    s.push(c);
                    self.advance();
                }
            }
        }
    }

    fn read_string(&mut self) -> Result<String, String> {
        let mut s = String::new();
        loop {
            match self.cur() {
                None | Some('\n') => return Err("Unterminated string literal".to_string()),
                Some('"') => {
                    self.advance();
                    return Ok(s);
                }
                Some('\\') => {
                    self.advance();
                    match self.cur() {
                        Some('n') => { s.push('\n'); self.advance(); }
                        Some('t') => { s.push('\t'); self.advance(); }
                        Some('\\') => { s.push('\\'); self.advance(); }
                        Some('"') => { s.push('"'); self.advance(); }
                        Some(c) => {
                            s.push('\\');
                            s.push(c);
                            self.advance();
                        }
                        None => return Err("Unterminated string literal".to_string()),
                    }
                }
                Some(c) => {
                    s.push(c);
                    self.advance();
                }
            }
        }
    }

    fn read_integer(&mut self) -> (i64, String, Option<String>) {
        let mut text = String::new();
        while let Some(c) = self.cur() {
            if c.is_ascii_digit() {
                text.push(c);
                self.advance();
            } else {
                break;
            }
        }
        let warn = if text.len() > 1 && text.starts_with('0') {
            Some(format!("Leading zeros in integer literal '{}' are not allowed", text))
        } else {
            None
        };
        let n = text.parse::<i64>().unwrap_or(0);
        (n, text, warn)
    }

    fn read_ident(&mut self) -> String {
        let mut s = String::new();
        while let Some(c) = self.cur() {
            if c.is_alphanumeric() || c == '_' {
                s.push(c);
                self.advance();
            } else {
                break;
            }
        }
        s
    }
}

fn keyword_or_ident(s: &str) -> TokenKind {
    match s {
        "var" => TokenKind::Var,
        "if" => TokenKind::If,
        "else" => TokenKind::Else,
        "while" => TokenKind::While,
        "for" => TokenKind::For,
        "break" => TokenKind::Break,
        "continue" => TokenKind::Continue,
        "proc" => TokenKind::Proc,
        "return" => TokenKind::Return,
        "true" => TokenKind::True,
        "false" => TokenKind::False,
        "null" => TokenKind::Null,
        "len" => TokenKind::Len,
        "str" => TokenKind::Str,
        "int" => TokenKind::Int,
        "string" => TokenKind::StringType,
        "bool" => TokenKind::BoolType,
        "use" => TokenKind::Use,
        _ => TokenKind::Ident(s.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_tokenize_basic_program() {
        let src = "proc main() { var x = 1 + 2; }";
        let mut lexer = Lexer::new(src);
        let (tokens, errors) = lexer.tokenize();
        assert!(errors.is_empty(), "unexpected lex errors: {:?}", errors);
        let kinds: Vec<_> = tokens.iter().map(|t| &t.kind).collect();
        assert!(matches!(kinds[0], TokenKind::Proc));
        assert!(matches!(kinds[1], TokenKind::Ident(n) if n == "main"));
        assert!(matches!(kinds[2], TokenKind::LParen));
        assert!(matches!(kinds[3], TokenKind::RParen));
        assert!(matches!(kinds[4], TokenKind::LBrace));
        assert!(matches!(kinds[5], TokenKind::Var));
        assert!(matches!(kinds[6], TokenKind::Ident(n) if n == "x"));
        assert!(matches!(kinds[7], TokenKind::Assign));
        assert!(matches!(kinds[8], TokenKind::Integer(1)));
        assert!(matches!(kinds[9], TokenKind::Plus));
        assert!(matches!(kinds[10], TokenKind::Integer(2)));
        assert!(matches!(kinds[11], TokenKind::Semicolon));
        assert!(matches!(kinds[12], TokenKind::RBrace));
        assert!(matches!(kinds[13], TokenKind::Eof));
    }

    #[test]
    fn test_leading_zero_warning() {
        let src = "var x = 01;";
        let mut lexer = Lexer::new(src);
        let (_, errors) = lexer.tokenize();
        assert!(!errors.is_empty());
        assert!(errors[0].message.contains("Leading zeros"));
    }

    #[test]
    fn test_illegal_single_ampersand() {
        let src = "var x = a & b;";
        let mut lexer = Lexer::new(src);
        let (_, errors) = lexer.tokenize();
        assert!(!errors.is_empty());
        assert!(errors[0].message.contains("&&"));
    }

    #[test]
    fn test_unterminated_string() {
        let src = "var x = \"hello;";
        let mut lexer = Lexer::new(src);
        let (_, errors) = lexer.tokenize();
        assert!(!errors.is_empty());
    }

    #[test]
    fn test_positions() {
        let src = "var x = 1;";
        let mut lexer = Lexer::new(src);
        let (tokens, _) = lexer.tokenize();
        assert_eq!(tokens[0].range.start.line, 0);
        assert_eq!(tokens[0].range.start.character, 0);
        assert_eq!(tokens[1].range.start.character, 4);
    }
}
