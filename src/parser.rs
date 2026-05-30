// SPDX-FileCopyrightText: AnmiTaliDev <anmitalidev@nuros.org>
// SPDX-License-Identifier: GPL-3.0

use tower_lsp::lsp_types::{Position, Range};
use crate::ast::*;
use crate::lexer::{Token, TokenKind};

#[derive(Debug, Clone)]
pub struct ParseError {
    pub message: String,
    pub range: Range,
}

pub struct Parser {
    tokens: Vec<Token>,
    pos: usize,
    pub errors: Vec<ParseError>,
}

impl Parser {
    pub fn new(tokens: Vec<Token>) -> Self {
        Self { tokens, pos: 0, errors: Vec::new() }
    }

    fn cur(&self) -> &Token {
        &self.tokens[self.pos.min(self.tokens.len() - 1)]
    }

    fn advance(&mut self) -> &Token {
        let t = &self.tokens[self.pos.min(self.tokens.len() - 1)];
        if self.pos < self.tokens.len() - 1 {
            self.pos += 1;
        }
        t
    }

    fn cur_pos(&self) -> Position {
        self.cur().range.start
    }

    fn expect(&mut self, kind: &TokenKind) -> Result<Token, ParseError> {
        if std::mem::discriminant(&self.cur().kind) == std::mem::discriminant(kind) {
            Ok(self.advance().clone())
        } else {
            let range = self.cur().range;
            Err(ParseError {
                message: format!("Expected {:?}, got {:?}", kind, self.cur().kind),
                range,
            })
        }
    }

    fn expect_ident(&mut self) -> Result<Spanned<String>, ParseError> {
        match self.cur().kind.clone() {
            TokenKind::Ident(name) => {
                let span = Span::new(self.cur().range.start, self.cur().range.end);
                self.advance();
                Ok(Spanned::new(name, span))
            }
            _ => {
                let range = self.cur().range;
                Err(ParseError {
                    message: format!("Expected identifier, got {:?}", self.cur().kind),
                    range,
                })
            }
        }
    }

    fn sync_to_semi_or_brace(&mut self) {
        loop {
            match &self.cur().kind {
                TokenKind::Semicolon => { self.advance(); break; }
                TokenKind::RBrace | TokenKind::Eof => break,
                _ => { self.advance(); }
            }
        }
    }

    pub fn parse_program(&mut self) -> Program {
        let mut stmts = Vec::new();
        while !matches!(self.cur().kind, TokenKind::Eof) {
            match self.parse_top_level_stmt() {
                Some(s) => stmts.push(s),
                None => {}
            }
        }
        Program { stmts }
    }

    fn parse_top_level_stmt(&mut self) -> Option<Stmt> {
        match &self.cur().kind {
            TokenKind::Proc => self.parse_fn_decl(),
            TokenKind::Var => self.parse_var_decl(),
            TokenKind::Use => {
                self.advance();
                self.sync_to_semi_or_brace();
                None
            }
            _ => {
                let stmt = self.parse_stmt();
                stmt
            }
        }
    }

    fn parse_fn_decl(&mut self) -> Option<Stmt> {
        let start = self.cur_pos();
        self.advance(); // consume 'proc'

        let name = match self.expect_ident() {
            Ok(n) => n,
            Err(e) => {
                self.errors.push(e);
                self.sync_to_semi_or_brace();
                return None;
            }
        };

        if let Err(e) = self.expect(&TokenKind::LParen) {
            self.errors.push(e);
            self.sync_to_semi_or_brace();
            return None;
        }

        let mut params = Vec::new();
        while !matches!(self.cur().kind, TokenKind::RParen | TokenKind::Eof) {
            let ty_span = Span::new(self.cur().range.start, self.cur().range.end);
            let ty_text = match self.cur().kind.clone() {
                TokenKind::Int => { self.advance(); "int".to_string() }
                TokenKind::StringType => { self.advance(); "string".to_string() }
                TokenKind::BoolType => { self.advance(); "bool".to_string() }
                TokenKind::Ident(s) => { self.advance(); s }
                _ => {
                    let range = self.cur().range;
                    self.errors.push(ParseError {
                        message: format!("Expected type in parameter, got {:?}", self.cur().kind),
                        range,
                    });
                    self.sync_to_semi_or_brace();
                    return None;
                }
            };

            if let Err(e) = self.expect(&TokenKind::Colon) {
                self.errors.push(e);
                self.sync_to_semi_or_brace();
                return None;
            }

            let param_name = match self.expect_ident() {
                Ok(n) => n,
                Err(e) => {
                    self.errors.push(e);
                    self.sync_to_semi_or_brace();
                    return None;
                }
            };

            params.push(Param {
                ty: Spanned::new(ty_text, ty_span),
                name: param_name,
            });

            if matches!(self.cur().kind, TokenKind::Comma) {
                self.advance();
            }
        }

        if let Err(e) = self.expect(&TokenKind::RParen) {
            self.errors.push(e);
            self.sync_to_semi_or_brace();
            return None;
        }

        let body = self.parse_block();
        let _ = start;
        Some(Stmt::FnDecl { name, params, body })
    }

    fn parse_block(&mut self) -> Block {
        if let Err(e) = self.expect(&TokenKind::LBrace) {
            self.errors.push(e);
            return Vec::new();
        }

        let mut stmts = Vec::new();
        while !matches!(self.cur().kind, TokenKind::RBrace | TokenKind::Eof) {
            if let Some(s) = self.parse_stmt() {
                stmts.push(s);
            }
        }

        if let Err(e) = self.expect(&TokenKind::RBrace) {
            self.errors.push(e);
        }

        stmts
    }

    fn parse_stmt(&mut self) -> Option<Stmt> {
        match &self.cur().kind.clone() {
            TokenKind::Var => self.parse_var_decl(),
            TokenKind::If => self.parse_if(),
            TokenKind::While => self.parse_while(),
            TokenKind::For => self.parse_for(),
            TokenKind::Return => self.parse_return(),
            TokenKind::Break => {
                let span = Span::new(self.cur().range.start, self.cur().range.end);
                self.advance();
                if let Err(e) = self.expect(&TokenKind::Semicolon) {
                    self.errors.push(e);
                }
                Some(Stmt::Break { span })
            }
            TokenKind::Continue => {
                let span = Span::new(self.cur().range.start, self.cur().range.end);
                self.advance();
                if let Err(e) = self.expect(&TokenKind::Semicolon) {
                    self.errors.push(e);
                }
                Some(Stmt::Continue { span })
            }
            TokenKind::Proc => self.parse_fn_decl(),
            TokenKind::Comment(_) | TokenKind::BlockComment(_) | TokenKind::DocComment(_) => {
                self.advance();
                None
            }
            TokenKind::RBrace | TokenKind::Eof => None,
            _ => self.parse_expr_or_assign(),
        }
    }

    fn parse_var_decl(&mut self) -> Option<Stmt> {
        self.advance(); // consume 'var'

        let name = match self.expect_ident() {
            Ok(n) => n,
            Err(e) => {
                self.errors.push(e);
                self.sync_to_semi_or_brace();
                return None;
            }
        };

        if let Err(e) = self.expect(&TokenKind::Assign) {
            self.errors.push(e);
            self.sync_to_semi_or_brace();
            return None;
        }

        let initializer = match self.parse_expr() {
            Some(e) => e,
            None => {
                self.sync_to_semi_or_brace();
                return None;
            }
        };

        if let Err(e) = self.expect(&TokenKind::Semicolon) {
            self.errors.push(ParseError {
                message: "Expected ';' after variable declaration".to_string(),
                range: e.range,
            });
        }

        Some(Stmt::VarDecl { name, initializer })
    }

    fn parse_if(&mut self) -> Option<Stmt> {
        self.advance(); // consume 'if'

        if let Err(e) = self.expect(&TokenKind::LParen) {
            self.errors.push(e);
            self.sync_to_semi_or_brace();
            return None;
        }

        let condition = match self.parse_expr() {
            Some(e) => e,
            None => {
                self.sync_to_semi_or_brace();
                return None;
            }
        };

        if let Err(e) = self.expect(&TokenKind::RParen) {
            self.errors.push(e);
            self.sync_to_semi_or_brace();
            return None;
        }

        let then_branch = self.parse_block();

        let else_branch = if matches!(self.cur().kind, TokenKind::Else) {
            self.advance();
            Some(self.parse_block())
        } else {
            None
        };

        Some(Stmt::If { condition, then_branch, else_branch })
    }

    fn parse_while(&mut self) -> Option<Stmt> {
        self.advance(); // consume 'while'

        if let Err(e) = self.expect(&TokenKind::LParen) {
            self.errors.push(e);
            self.sync_to_semi_or_brace();
            return None;
        }

        let condition = match self.parse_expr() {
            Some(e) => e,
            None => {
                self.sync_to_semi_or_brace();
                return None;
            }
        };

        if let Err(e) = self.expect(&TokenKind::RParen) {
            self.errors.push(e);
            self.sync_to_semi_or_brace();
            return None;
        }

        let body = self.parse_block();
        Some(Stmt::While { condition, body })
    }

    fn parse_for(&mut self) -> Option<Stmt> {
        self.advance(); // consume 'for'

        if let Err(e) = self.expect(&TokenKind::LParen) {
            self.errors.push(e);
            self.sync_to_semi_or_brace();
            return None;
        }

        let init = if matches!(self.cur().kind, TokenKind::Semicolon) {
            self.advance();
            None
        } else {
            let s = self.parse_stmt();
            s.map(Box::new)
        };

        let condition = if matches!(self.cur().kind, TokenKind::Semicolon) {
            self.advance();
            None
        } else {
            let e = self.parse_expr();
            if let Err(err) = self.expect(&TokenKind::Semicolon) {
                self.errors.push(err);
            }
            e
        };

        let increment = if matches!(self.cur().kind, TokenKind::RParen) {
            None
        } else {
            let s = self.parse_expr_or_assign_no_semi();
            s.map(Box::new)
        };

        if let Err(e) = self.expect(&TokenKind::RParen) {
            self.errors.push(e);
            self.sync_to_semi_or_brace();
            return None;
        }

        let body = self.parse_block();
        Some(Stmt::For { init, condition, increment, body })
    }

    fn parse_return(&mut self) -> Option<Stmt> {
        let span = Span::new(self.cur().range.start, self.cur().range.end);
        self.advance(); // consume 'return'

        if matches!(self.cur().kind, TokenKind::Semicolon) {
            self.advance();
            return Some(Stmt::Return { value: None, span });
        }

        let value = self.parse_expr();
        if let Err(e) = self.expect(&TokenKind::Semicolon) {
            self.errors.push(ParseError {
                message: "Expected ';' after return value".to_string(),
                range: e.range,
            });
        }
        Some(Stmt::Return { value, span })
    }

    fn parse_expr_or_assign(&mut self) -> Option<Stmt> {
        let stmt = self.parse_expr_or_assign_no_semi();
        if let Err(e) = self.expect(&TokenKind::Semicolon) {
            self.errors.push(ParseError {
                message: "Expected ';' after statement".to_string(),
                range: e.range,
            });
        }
        stmt
    }

    fn parse_expr_or_assign_no_semi(&mut self) -> Option<Stmt> {
        let expr = self.parse_expr()?;

        if matches!(self.cur().kind, TokenKind::Assign) {
            self.advance();
            let value = self.parse_expr()?;
            if let Expr::Ident(name) = expr {
                return Some(Stmt::Assign { name, value });
            } else {
                let range = self.cur().range;
                self.errors.push(ParseError {
                    message: "Left side of assignment must be an identifier".to_string(),
                    range,
                });
                return None;
            }
        }

        Some(Stmt::ExprStmt(expr))
    }

    fn parse_expr(&mut self) -> Option<Expr> {
        self.parse_logical_or()
    }

    fn parse_logical_or(&mut self) -> Option<Expr> {
        let mut left = self.parse_logical_and()?;
        while matches!(self.cur().kind, TokenKind::OrOr) {
            let op_range = self.cur().range;
            self.advance();
            let right = self.parse_logical_and()?;
            let span = Span::new(op_range.start, right.span().end);
            left = Expr::Binary { op: BinOp::Or, left: Box::new(left), right: Box::new(right), span };
        }
        Some(left)
    }

    fn parse_logical_and(&mut self) -> Option<Expr> {
        let mut left = self.parse_equality()?;
        while matches!(self.cur().kind, TokenKind::AndAnd) {
            let op_range = self.cur().range;
            self.advance();
            let right = self.parse_equality()?;
            let span = Span::new(op_range.start, right.span().end);
            left = Expr::Binary { op: BinOp::And, left: Box::new(left), right: Box::new(right), span };
        }
        Some(left)
    }

    fn parse_equality(&mut self) -> Option<Expr> {
        let mut left = self.parse_comparison()?;
        loop {
            let op = match &self.cur().kind {
                TokenKind::EqEq => BinOp::Eq,
                TokenKind::Ne => BinOp::Ne,
                _ => break,
            };
            let op_range = self.cur().range;
            self.advance();
            let right = self.parse_comparison()?;
            let span = Span::new(op_range.start, right.span().end);
            left = Expr::Binary { op, left: Box::new(left), right: Box::new(right), span };
        }
        Some(left)
    }

    fn parse_comparison(&mut self) -> Option<Expr> {
        let mut left = self.parse_addition()?;
        loop {
            let op = match &self.cur().kind {
                TokenKind::Lt => BinOp::Lt,
                TokenKind::Gt => BinOp::Gt,
                TokenKind::Le => BinOp::Le,
                TokenKind::Ge => BinOp::Ge,
                _ => break,
            };
            let op_range = self.cur().range;
            self.advance();
            let right = self.parse_addition()?;
            let span = Span::new(op_range.start, right.span().end);
            left = Expr::Binary { op, left: Box::new(left), right: Box::new(right), span };
        }
        Some(left)
    }

    fn parse_addition(&mut self) -> Option<Expr> {
        let mut left = self.parse_multiplication()?;
        loop {
            let op = match &self.cur().kind {
                TokenKind::Plus => BinOp::Add,
                TokenKind::Minus => BinOp::Sub,
                _ => break,
            };
            let op_range = self.cur().range;
            self.advance();
            let right = self.parse_multiplication()?;
            let span = Span::new(op_range.start, right.span().end);
            left = Expr::Binary { op, left: Box::new(left), right: Box::new(right), span };
        }
        Some(left)
    }

    fn parse_multiplication(&mut self) -> Option<Expr> {
        let mut left = self.parse_unary()?;
        loop {
            let op = match &self.cur().kind {
                TokenKind::Star => BinOp::Mul,
                TokenKind::Slash => BinOp::Div,
                TokenKind::Percent => BinOp::Mod,
                _ => break,
            };
            let op_range = self.cur().range;
            self.advance();
            let right = self.parse_unary()?;
            let span = Span::new(op_range.start, right.span().end);
            left = Expr::Binary { op, left: Box::new(left), right: Box::new(right), span };
        }
        Some(left)
    }

    fn parse_unary(&mut self) -> Option<Expr> {
        let start = self.cur().range.start;
        match &self.cur().kind {
            TokenKind::Minus => {
                self.advance();
                let operand = self.parse_primary()?;
                let span = Span::new(start, operand.span().end);
                Some(Expr::Unary { op: UnOp::Neg, operand: Box::new(operand), span })
            }
            TokenKind::Bang => {
                self.advance();
                let operand = self.parse_primary()?;
                let span = Span::new(start, operand.span().end);
                Some(Expr::Unary { op: UnOp::Not, operand: Box::new(operand), span })
            }
            _ => self.parse_primary(),
        }
    }

    fn parse_primary(&mut self) -> Option<Expr> {
        let start = self.cur().range.start;
        match self.cur().kind.clone() {
            TokenKind::Integer(n) => {
                let end = self.cur().range.end;
                self.advance();
                Some(Expr::IntLit { value: n, span: Span::new(start, end) })
            }
            TokenKind::StringLit(s) => {
                let end = self.cur().range.end;
                self.advance();
                Some(Expr::StrLit { value: s, span: Span::new(start, end) })
            }
            TokenKind::True => {
                let end = self.cur().range.end;
                self.advance();
                Some(Expr::BoolLit { value: true, span: Span::new(start, end) })
            }
            TokenKind::False => {
                let end = self.cur().range.end;
                self.advance();
                Some(Expr::BoolLit { value: false, span: Span::new(start, end) })
            }
            TokenKind::Null => {
                let end = self.cur().range.end;
                self.advance();
                Some(Expr::Null { span: Span::new(start, end) })
            }
            TokenKind::Len => {
                self.advance();
                if let Err(e) = self.expect(&TokenKind::LParen) {
                    self.errors.push(e);
                    return None;
                }
                let arg = self.parse_expr()?;
                let end = self.cur().range.end;
                if let Err(e) = self.expect(&TokenKind::RParen) {
                    self.errors.push(e);
                    return None;
                }
                Some(Expr::Len { arg: Box::new(arg), span: Span::new(start, end) })
            }
            TokenKind::Str => {
                self.advance();
                if let Err(e) = self.expect(&TokenKind::LParen) {
                    self.errors.push(e);
                    return None;
                }
                let arg = self.parse_expr()?;
                let end = self.cur().range.end;
                if let Err(e) = self.expect(&TokenKind::RParen) {
                    self.errors.push(e);
                    return None;
                }
                Some(Expr::Str { arg: Box::new(arg), span: Span::new(start, end) })
            }
            TokenKind::Int => {
                self.advance();
                if let Err(e) = self.expect(&TokenKind::LParen) {
                    self.errors.push(e);
                    return None;
                }
                let arg = self.parse_expr()?;
                let end = self.cur().range.end;
                if let Err(e) = self.expect(&TokenKind::RParen) {
                    self.errors.push(e);
                    return None;
                }
                Some(Expr::Int { arg: Box::new(arg), span: Span::new(start, end) })
            }
            TokenKind::Ident(name) => {
                let name_span = Span::new(self.cur().range.start, self.cur().range.end);
                self.advance();

                if matches!(self.cur().kind, TokenKind::LParen) {
                    self.advance();
                    let mut args = Vec::new();
                    while !matches!(self.cur().kind, TokenKind::RParen | TokenKind::Eof) {
                        if let Some(arg) = self.parse_expr() {
                            args.push(arg);
                        } else {
                            break;
                        }
                        if matches!(self.cur().kind, TokenKind::Comma) {
                            self.advance();
                        } else {
                            break;
                        }
                    }
                    if let Err(e) = self.expect(&TokenKind::RParen) {
                        self.errors.push(e);
                    }
                    Some(Expr::Call { name: Spanned::new(name, name_span), args })
                } else {
                    Some(Expr::Ident(Spanned::new(name, name_span)))
                }
            }
            TokenKind::LParen => {
                self.advance();
                let expr = self.parse_expr()?;
                if let Err(e) = self.expect(&TokenKind::RParen) {
                    self.errors.push(e);
                }
                Some(expr)
            }
            _ => {
                let range = self.cur().range;
                self.errors.push(ParseError {
                    message: format!("Unexpected token in expression: {:?}", self.cur().kind),
                    range,
                });
                self.advance();
                None
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lexer::Lexer;

    fn parse(src: &str) -> (Program, Vec<ParseError>) {
        let mut lexer = Lexer::new(src);
        let (tokens, _) = lexer.tokenize();
        let mut parser = Parser::new(tokens);
        let program = parser.parse_program();
        let errors = parser.errors.clone();
        (program, errors)
    }

    #[test]
    fn test_parse_var_decl() {
        let (prog, errors) = parse("proc main() { var x = 1 + 2; }");
        assert!(errors.is_empty(), "parse errors: {:?}", errors);
        assert_eq!(prog.stmts.len(), 1);
        if let Stmt::FnDecl { name, body, .. } = &prog.stmts[0] {
            assert_eq!(name.value, "main");
            assert_eq!(body.len(), 1);
            if let Stmt::VarDecl { name: vname, initializer } = &body[0] {
                assert_eq!(vname.value, "x");
                assert!(matches!(initializer, Expr::Binary { op: BinOp::Add, .. }));
            } else {
                panic!("expected VarDecl");
            }
        } else {
            panic!("expected FnDecl");
        }
    }

    #[test]
    fn test_parse_function_with_params() {
        let (prog, errors) = parse("proc add(int: a, int: b) { return a + b; }");
        assert!(errors.is_empty(), "parse errors: {:?}", errors);
        if let Stmt::FnDecl { params, .. } = &prog.stmts[0] {
            assert_eq!(params.len(), 2);
            assert_eq!(params[0].ty.value, "int");
            assert_eq!(params[0].name.value, "a");
        }
    }

    #[test]
    fn test_parse_if_else() {
        let (prog, errors) = parse("proc main() { if (true) { var x = 1; } else { var x = 2; } }");
        assert!(errors.is_empty(), "parse errors: {:?}", errors);
        if let Stmt::FnDecl { body, .. } = &prog.stmts[0] {
            assert!(matches!(&body[0], Stmt::If { else_branch: Some(_), .. }));
        }
    }
}
