// SPDX-FileCopyrightText: AnmiTaliDev <anmitalidev@nuros.org>
// SPDX-License-Identifier: GPL-3.0

use ropey::Rope;
use tower_lsp::lsp_types::Diagnostic;
use crate::ast::Program;
use crate::lexer::Token;
use crate::semantic::SymbolTable;

pub struct DocumentState {
    pub rope: Rope,
    pub tokens: Vec<Token>,
    pub ast: Option<Program>,
    pub symbol_table: Option<SymbolTable>,
    pub diagnostics: Vec<Diagnostic>,
}

impl DocumentState {
    pub fn new(text: &str) -> Self {
        let rope = Rope::from_str(text);
        let (tokens, ast, symbol_table, diagnostics) = analyze_text(text);
        Self { rope, tokens, ast, symbol_table, diagnostics }
    }

    pub fn update(&mut self, text: &str) {
        self.rope = Rope::from_str(text);
        let (tokens, ast, symbol_table, diagnostics) = analyze_text(text);
        self.tokens = tokens;
        self.ast = ast;
        self.symbol_table = symbol_table;
        self.diagnostics = diagnostics;
    }
}

fn analyze_text(
    text: &str,
) -> (Vec<crate::lexer::Token>, Option<Program>, Option<SymbolTable>, Vec<Diagnostic>) {
    use crate::lexer::Lexer;
    use crate::parser::Parser;
    use crate::semantic;

    let mut lexer = Lexer::new(text);
    let (tokens, lex_errors) = lexer.tokenize();

    let mut diagnostics: Vec<Diagnostic> = lex_errors
        .into_iter()
        .map(|e| Diagnostic {
            range: e.range,
            severity: Some(tower_lsp::lsp_types::DiagnosticSeverity::ERROR),
            source: Some("brood".to_string()),
            message: e.message,
            ..Default::default()
        })
        .collect();

    let mut parser = Parser::new(tokens.clone());
    let program = parser.parse_program();

    for pe in parser.errors {
        diagnostics.push(Diagnostic {
            range: pe.range,
            severity: Some(tower_lsp::lsp_types::DiagnosticSeverity::ERROR),
            source: Some("brood".to_string()),
            message: pe.message,
            ..Default::default()
        });
    }

    let sem = semantic::analyze(&program);
    diagnostics.extend(sem.diagnostics);

    (tokens, Some(program), Some(sem.symbol_table), diagnostics)
}
