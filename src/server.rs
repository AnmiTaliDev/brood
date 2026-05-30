// SPDX-FileCopyrightText: AnmiTaliDev <anmitalidev@nuros.org>
// SPDX-License-Identifier: GPL-3.0

use std::sync::Arc;
use dashmap::DashMap;
use tower_lsp::jsonrpc::Result;
use tower_lsp::lsp_types::*;
use tower_lsp::{Client, LanguageServer};

use crate::ast::{Expr, Program, Stmt};
use crate::document::DocumentState;
use crate::formatter;
use crate::lexer::{Token, TokenKind};
use crate::semantic::{NestType, SymbolKind};

pub struct Backend {
    client: Client,
    documents: Arc<DashMap<Url, DocumentState>>,
}

impl Backend {
    pub fn new(client: Client) -> Self {
        Self {
            client,
            documents: Arc::new(DashMap::new()),
        }
    }

    async fn publish(&self, uri: Url, diagnostics: Vec<Diagnostic>) {
        self.client
            .publish_diagnostics(uri, diagnostics, None)
            .await;
    }

    fn get_text(&self, uri: &Url) -> Option<String> {
        self.documents.get(uri).map(|d| d.rope.to_string())
    }
}

fn keyword_doc(kw: &str) -> Option<String> {
    let s = match kw {
        "proc" => "Declare a procedure (function).\nSyntax: proc name(type: param, ...) { ... }",
        "var" => "Declare a local variable.\nSyntax: var name = expr;",
        "if" => "Conditional branch.\nSyntax: if (cond) { ... } else { ... }",
        "else" => "Alternative branch of an if statement.",
        "while" => "Loop while condition is true.\nSyntax: while (cond) { ... }",
        "for" => "C-style for loop.\nSyntax: for (init; cond; incr) { ... }",
        "return" => "Return a value from the current function.",
        "break" => "Exit the nearest enclosing loop.",
        "continue" => "Skip to the next iteration of the nearest enclosing loop.",
        "true" => "Boolean literal: true",
        "false" => "Boolean literal: false",
        "null" => "Null value",
        _ => return None,
    };
    Some(s.to_string())
}

fn builtin_doc(name: &str) -> Option<String> {
    let s = match name {
        "print" => "print(string: content) — print content without newline",
        "println" => "println(string: content) — print content with newline",
        "printn" => "printn(int: n) — print integer",
        "len" => "len(string: s) -> int — length of string",
        "str" => "str(int: n) -> string — convert int to string",
        "int" => "int(string: s) -> int — convert string to int",
        "concat" => "concat(string: a, string: b) -> string — concatenate two strings",
        "strlen" => "strlen(string: s) -> int — length of string",
        "memcpy" => "memcpy(int: dest, int: src, int: count) -> void — copy memory",
        "open" => "open(string: path) -> int — open file, returns fd",
        "read" => "read(int: fd, int: buf) -> int — read from fd",
        "write" => "write(int: fd, string: content) -> int — write to fd",
        "delete" => "delete(string: path) -> void — delete file",
        "sbrk" => "sbrk(int: increment) -> int — extend heap",
        "read_byte" => "read_byte(int: offset) -> int — read byte at offset",
        "write_byte" => "write_byte(int: offset, int: value) -> void — write byte at offset",
        "spawn" => "spawn(...) -> int — spawn process",
        _ => return None,
    };
    Some(s.to_string())
}

fn token_at_pos<'a>(tokens: &'a [Token], pos: &Position) -> Option<&'a Token> {
    tokens.iter().find(|t| {
        let s = (t.range.start.line, t.range.start.character);
        let e = (t.range.end.line, t.range.end.character);
        let p = (pos.line, pos.character);
        p >= s && p <= e
    })
}

fn ident_at_pos<'a>(tokens: &'a [Token], pos: &Position) -> Option<&'a str> {
    token_at_pos(tokens, pos).and_then(|t| {
        if let TokenKind::Ident(ref n) = t.kind {
            Some(n.as_str())
        } else {
            None
        }
    })
}

fn token_name_at_pos(tokens: &[Token], pos: &Position) -> Option<String> {
    token_at_pos(tokens, pos).map(|t| match &t.kind {
        TokenKind::Ident(n) => n.clone(),
        TokenKind::Var => "var".to_string(),
        TokenKind::If => "if".to_string(),
        TokenKind::Else => "else".to_string(),
        TokenKind::While => "while".to_string(),
        TokenKind::For => "for".to_string(),
        TokenKind::Break => "break".to_string(),
        TokenKind::Continue => "continue".to_string(),
        TokenKind::Proc => "proc".to_string(),
        TokenKind::Return => "return".to_string(),
        TokenKind::True => "true".to_string(),
        TokenKind::False => "false".to_string(),
        TokenKind::Null => "null".to_string(),
        TokenKind::Len => "len".to_string(),
        TokenKind::Str => "str".to_string(),
        TokenKind::Int => "int".to_string(),
        _ => String::new(),
    })
}

const TOKEN_TYPES: &[&str] = &[
    "keyword", "function", "variable", "parameter", "type",
    "string", "number", "operator", "comment",
];

fn sem_token_type_index(name: &str) -> Option<u32> {
    TOKEN_TYPES.iter().position(|&t| t == name).map(|i| i as u32)
}

fn build_semantic_tokens(tokens: &[Token], symbol_table: &crate::semantic::SymbolTable) -> Vec<SemanticToken> {
    let mut result = Vec::new();
    let mut prev_line = 0u32;
    let mut prev_char = 0u32;

    let classify = |t: &Token| -> Option<(&str, u32)> {
        match &t.kind {
            TokenKind::Var | TokenKind::If | TokenKind::Else | TokenKind::While
            | TokenKind::For | TokenKind::Break | TokenKind::Continue
            | TokenKind::Proc | TokenKind::Return
            | TokenKind::True | TokenKind::False | TokenKind::Null => Some(("keyword", 0)),
            TokenKind::Int | TokenKind::StringType | TokenKind::BoolType
            | TokenKind::Len | TokenKind::Str => Some(("type", 0)),
            TokenKind::StringLit(_) => Some(("string", 0)),
            TokenKind::Integer(_) => Some(("number", 0)),
            TokenKind::Plus | TokenKind::Minus | TokenKind::Star | TokenKind::Slash
            | TokenKind::Percent | TokenKind::AndAnd | TokenKind::OrOr | TokenKind::Bang
            | TokenKind::EqEq | TokenKind::Ne | TokenKind::Lt | TokenKind::Gt
            | TokenKind::Le | TokenKind::Ge | TokenKind::Assign => Some(("operator", 0)),
            TokenKind::Comment(_) | TokenKind::BlockComment(_) | TokenKind::DocComment(_) => Some(("comment", 0)),
            TokenKind::Ident(name) => {
                if let Some(sym) = symbol_table.get(name.as_str()) {
                    match sym.kind {
                        SymbolKind::Function | SymbolKind::BuiltIn => Some(("function", 0)),
                        SymbolKind::Parameter => Some(("parameter", 0)),
                        SymbolKind::Variable => Some(("variable", 0)),
                    }
                } else {
                    Some(("variable", 0))
                }
            }
            _ => None,
        }
    };

    for token in tokens {
        if let Some((type_name, modifiers)) = classify(token) {
            if let Some(type_idx) = sem_token_type_index(type_name) {
                let line = token.range.start.line;
                let char = token.range.start.character;
                let length = token.text.len() as u32;

                let delta_line = line - prev_line;
                let delta_start = if delta_line == 0 { char - prev_char } else { char };

                result.push(SemanticToken {
                    delta_line,
                    delta_start,
                    length,
                    token_type: type_idx,
                    token_modifiers_bitset: modifiers,
                });

                prev_line = line;
                prev_char = char;
            }
        }
    }

    result
}

fn find_refs_in_program(program: &Program, name: &str) -> Vec<Range> {
    let mut refs = Vec::new();
    for stmt in &program.stmts {
        collect_refs_stmt(stmt, name, &mut refs);
    }
    refs
}

fn collect_refs_stmt(stmt: &Stmt, name: &str, out: &mut Vec<Range>) {
    match stmt {
        Stmt::FnDecl { name: fn_name, params, body } => {
            if fn_name.value == name {
                out.push(Range::new(fn_name.span.start, fn_name.span.end));
            }
            for p in params {
                if p.name.value == name {
                    out.push(Range::new(p.name.span.start, p.name.span.end));
                }
            }
            for s in body {
                collect_refs_stmt(s, name, out);
            }
        }
        Stmt::VarDecl { name: vn, initializer } => {
            if vn.value == name {
                out.push(Range::new(vn.span.start, vn.span.end));
            }
            collect_refs_expr(initializer, name, out);
        }
        Stmt::Assign { name: vn, value } => {
            if vn.value == name {
                out.push(Range::new(vn.span.start, vn.span.end));
            }
            collect_refs_expr(value, name, out);
        }
        Stmt::If { condition, then_branch, else_branch } => {
            collect_refs_expr(condition, name, out);
            for s in then_branch { collect_refs_stmt(s, name, out); }
            if let Some(eb) = else_branch {
                for s in eb { collect_refs_stmt(s, name, out); }
            }
        }
        Stmt::While { condition, body } => {
            collect_refs_expr(condition, name, out);
            for s in body { collect_refs_stmt(s, name, out); }
        }
        Stmt::For { init, condition, increment, body } => {
            if let Some(i) = init { collect_refs_stmt(i, name, out); }
            if let Some(c) = condition { collect_refs_expr(c, name, out); }
            if let Some(inc) = increment { collect_refs_stmt(inc, name, out); }
            for s in body { collect_refs_stmt(s, name, out); }
        }
        Stmt::Return { value, .. } => {
            if let Some(v) = value { collect_refs_expr(v, name, out); }
        }
        Stmt::ExprStmt(e) => collect_refs_expr(e, name, out),
        _ => {}
    }
}

fn collect_refs_expr(expr: &Expr, name: &str, out: &mut Vec<Range>) {
    match expr {
        Expr::Ident(s) if s.value == name => {
            out.push(Range::new(s.span.start, s.span.end));
        }
        Expr::Call { name: n, args } => {
            if n.value == name {
                out.push(Range::new(n.span.start, n.span.end));
            }
            for arg in args { collect_refs_expr(arg, name, out); }
        }
        Expr::Binary { left, right, .. } => {
            collect_refs_expr(left, name, out);
            collect_refs_expr(right, name, out);
        }
        Expr::Unary { operand, .. } => collect_refs_expr(operand, name, out),
        Expr::Len { arg, .. } | Expr::Str { arg, .. } | Expr::Int { arg, .. } => {
            collect_refs_expr(arg, name, out);
        }
        Expr::Index { array, index, .. } => {
            collect_refs_expr(array, name, out);
            collect_refs_expr(index, name, out);
        }
        _ => {}
    }
}

fn find_def_in_program(program: &Program, name: &str) -> Option<Range> {
    for stmt in &program.stmts {
        if let Some(r) = find_def_stmt(stmt, name) {
            return Some(r);
        }
    }
    None
}

fn find_def_stmt(stmt: &Stmt, name: &str) -> Option<Range> {
    match stmt {
        Stmt::FnDecl { name: fn_name, body, .. } => {
            if fn_name.value == name {
                return Some(Range::new(fn_name.span.start, fn_name.span.end));
            }
            for s in body {
                if let Some(r) = find_def_stmt(s, name) {
                    return Some(r);
                }
            }
            None
        }
        Stmt::VarDecl { name: vn, .. } => {
            if vn.value == name {
                Some(Range::new(vn.span.start, vn.span.end))
            } else {
                None
            }
        }
        Stmt::If { then_branch, else_branch, .. } => {
            for s in then_branch {
                if let Some(r) = find_def_stmt(s, name) { return Some(r); }
            }
            if let Some(eb) = else_branch {
                for s in eb {
                    if let Some(r) = find_def_stmt(s, name) { return Some(r); }
                }
            }
            None
        }
        Stmt::While { body, .. } | Stmt::For { body, .. } => {
            for s in body {
                if let Some(r) = find_def_stmt(s, name) { return Some(r); }
            }
            None
        }
        _ => None,
    }
}

#[tower_lsp::async_trait]
impl LanguageServer for Backend {
    async fn initialize(&self, _: InitializeParams) -> Result<InitializeResult> {
        Ok(InitializeResult {
            capabilities: ServerCapabilities {
                text_document_sync: Some(TextDocumentSyncCapability::Kind(
                    TextDocumentSyncKind::FULL,
                )),
                hover_provider: Some(HoverProviderCapability::Simple(true)),
                completion_provider: Some(CompletionOptions {
                    trigger_characters: Some(vec![]),
                    ..Default::default()
                }),
                definition_provider: Some(OneOf::Left(true)),
                references_provider: Some(OneOf::Left(true)),
                document_symbol_provider: Some(OneOf::Left(true)),
                semantic_tokens_provider: Some(
                    SemanticTokensServerCapabilities::SemanticTokensOptions(
                        SemanticTokensOptions {
                            legend: SemanticTokensLegend {
                                token_types: TOKEN_TYPES
                                    .iter()
                                    .map(|t| SemanticTokenType::new(t))
                                    .collect(),
                                token_modifiers: vec![],
                            },
                            full: Some(SemanticTokensFullOptions::Bool(true)),
                            ..Default::default()
                        },
                    ),
                ),
                document_formatting_provider: Some(OneOf::Left(true)),
                code_action_provider: Some(CodeActionProviderCapability::Simple(true)),
                signature_help_provider: Some(SignatureHelpOptions {
                    trigger_characters: Some(vec!["(".to_string(), ",".to_string()]),
                    ..Default::default()
                }),
                rename_provider: Some(OneOf::Left(true)),
                inlay_hint_provider: Some(OneOf::Left(true)),
                ..Default::default()
            },
            server_info: Some(ServerInfo {
                name: "brood".to_string(),
                version: Some(env!("CARGO_PKG_VERSION").to_string()),
            }),
        })
    }

    async fn initialized(&self, _: InitializedParams) {
        self.client.log_message(MessageType::INFO, "brood LSP server ready").await;
    }

    async fn shutdown(&self) -> Result<()> {
        Ok(())
    }

    async fn did_open(&self, params: DidOpenTextDocumentParams) {
        let uri = params.text_document.uri;
        let text = params.text_document.text;
        let state = DocumentState::new(&text);
        let diags = state.diagnostics.clone();
        self.documents.insert(uri.clone(), state);
        self.publish(uri, diags).await;
    }

    async fn did_change(&self, params: DidChangeTextDocumentParams) {
        let uri = params.text_document.uri;
        if let Some(change) = params.content_changes.into_iter().last() {
            if let Some(mut state) = self.documents.get_mut(&uri) {
                state.update(&change.text);
                let diags = state.diagnostics.clone();
                drop(state);
                self.publish(uri, diags).await;
            } else {
                let state = DocumentState::new(&change.text);
                let diags = state.diagnostics.clone();
                self.documents.insert(uri.clone(), state);
                self.publish(uri, diags).await;
            }
        }
    }

    async fn did_close(&self, params: DidCloseTextDocumentParams) {
        self.documents.remove(&params.text_document.uri);
        self.publish(params.text_document.uri, vec![]).await;
    }

    async fn hover(&self, params: HoverParams) -> Result<Option<Hover>> {
        let uri = &params.text_document_position_params.text_document.uri;
        let pos = params.text_document_position_params.position;

        let doc = match self.documents.get(uri) {
            Some(d) => d,
            None => return Ok(None),
        };

        let name = match token_name_at_pos(&doc.tokens, &pos) {
            Some(n) if !n.is_empty() => n,
            _ => return Ok(None),
        };

        let content = if let Some(doc_text) = keyword_doc(&name) {
            doc_text
        } else if let Some(doc_text) = builtin_doc(&name) {
            doc_text
        } else if let Some(sym_table) = &doc.symbol_table {
            if let Some(sym) = sym_table.get(&name) {
                match sym.kind {
                    SymbolKind::Variable => format!("({})\u{a0}{}", sym.ty.display(), name),
                    SymbolKind::Parameter => format!("(parameter {})\u{a0}{}", sym.ty.display(), name),
                    SymbolKind::Function | SymbolKind::BuiltIn => {
                        let params: Vec<String> = sym.params.iter()
                            .map(|(n, t)| format!("{}: {}", t.display(), n))
                            .collect();
                        format!("proc {}({})", name, params.join(", "))
                    }
                }
            } else {
                return Ok(None);
            }
        } else {
            return Ok(None);
        };

        Ok(Some(Hover {
            contents: HoverContents::Markup(MarkupContent {
                kind: MarkupKind::Markdown,
                value: format!("```nest\n{}\n```", content),
            }),
            range: None,
        }))
    }

    async fn completion(&self, params: CompletionParams) -> Result<Option<CompletionResponse>> {
        let uri = &params.text_document_position.text_document.uri;
        let mut items: Vec<CompletionItem> = Vec::new();

        // Keywords
        for kw in &[
            "var", "if", "else", "while", "for", "break", "continue",
            "proc", "return", "true", "false", "null",
        ] {
            items.push(CompletionItem {
                label: kw.to_string(),
                kind: Some(CompletionItemKind::KEYWORD),
                detail: keyword_doc(kw).map(|d| d.lines().next().unwrap_or("").to_string()),
                ..Default::default()
            });
        }

        // Built-ins
        for name in &[
            "print", "println", "printn", "strlen", "memcpy", "concat",
            "open", "read", "write", "delete", "sbrk", "read_byte", "write_byte", "spawn",
            "len", "str", "int",
        ] {
            items.push(CompletionItem {
                label: name.to_string(),
                kind: Some(CompletionItemKind::FUNCTION),
                detail: builtin_doc(name),
                ..Default::default()
            });
        }

        // User symbols
        if let Some(doc) = self.documents.get(uri) {
            if let Some(sym_table) = &doc.symbol_table {
                for (name, sym) in sym_table.iter() {
                    match sym.kind {
                        SymbolKind::BuiltIn => {}
                        SymbolKind::Function => {
                            let params: Vec<String> = sym.params.iter()
                                .map(|(n, t)| format!("{}: {}", t.display(), n))
                                .collect();
                            items.push(CompletionItem {
                                label: name.clone(),
                                kind: Some(CompletionItemKind::FUNCTION),
                                detail: Some(format!("proc {}({})", name, params.join(", "))),
                                ..Default::default()
                            });
                        }
                        SymbolKind::Variable | SymbolKind::Parameter => {
                            items.push(CompletionItem {
                                label: name.clone(),
                                kind: Some(CompletionItemKind::VARIABLE),
                                detail: Some(sym.ty.display().to_string()),
                                ..Default::default()
                            });
                        }
                    }
                }
            }
        }

        Ok(Some(CompletionResponse::Array(items)))
    }

    async fn goto_definition(
        &self,
        params: GotoDefinitionParams,
    ) -> Result<Option<GotoDefinitionResponse>> {
        let uri = &params.text_document_position_params.text_document.uri;
        let pos = params.text_document_position_params.position;

        let doc = match self.documents.get(uri) {
            Some(d) => d,
            None => return Ok(None),
        };

        let name = match ident_at_pos(&doc.tokens, &pos) {
            Some(n) => n.to_string(),
            None => return Ok(None),
        };

        if let Some(program) = &doc.ast {
            if let Some(range) = find_def_in_program(program, &name) {
                return Ok(Some(GotoDefinitionResponse::Scalar(Location {
                    uri: uri.clone(),
                    range,
                })));
            }
        }

        Ok(None)
    }

    async fn references(&self, params: ReferenceParams) -> Result<Option<Vec<Location>>> {
        let uri = &params.text_document_position.text_document.uri;
        let pos = params.text_document_position.position;

        let doc = match self.documents.get(uri) {
            Some(d) => d,
            None => return Ok(None),
        };

        let name = match ident_at_pos(&doc.tokens, &pos) {
            Some(n) => n.to_string(),
            None => return Ok(None),
        };

        if let Some(program) = &doc.ast {
            let ranges = find_refs_in_program(program, &name);
            let locs: Vec<Location> = ranges
                .into_iter()
                .map(|r| Location { uri: uri.clone(), range: r })
                .collect();
            return Ok(Some(locs));
        }

        Ok(None)
    }

    async fn document_symbol(
        &self,
        params: DocumentSymbolParams,
    ) -> Result<Option<DocumentSymbolResponse>> {
        let uri = &params.text_document.uri;

        let doc = match self.documents.get(uri) {
            Some(d) => d,
            None => return Ok(None),
        };

        let program = match &doc.ast {
            Some(p) => p,
            None => return Ok(None),
        };

        let mut symbols: Vec<SymbolInformation> = Vec::new();

        for stmt in &program.stmts {
            match stmt {
                Stmt::FnDecl { name, .. } => {
                    #[allow(deprecated)]
                    symbols.push(SymbolInformation {
                        name: name.value.clone(),
                        kind: tower_lsp::lsp_types::SymbolKind::FUNCTION,
                        tags: None,
                        deprecated: None,
                        location: Location {
                            uri: uri.clone(),
                            range: Range::new(name.span.start, name.span.end),
                        },
                        container_name: None,
                    });
                }
                Stmt::VarDecl { name, .. } => {
                    #[allow(deprecated)]
                    symbols.push(SymbolInformation {
                        name: name.value.clone(),
                        kind: tower_lsp::lsp_types::SymbolKind::VARIABLE,
                        tags: None,
                        deprecated: None,
                        location: Location {
                            uri: uri.clone(),
                            range: Range::new(name.span.start, name.span.end),
                        },
                        container_name: None,
                    });
                }
                _ => {}
            }
        }

        Ok(Some(DocumentSymbolResponse::Flat(symbols)))
    }

    async fn semantic_tokens_full(
        &self,
        params: SemanticTokensParams,
    ) -> Result<Option<SemanticTokensResult>> {
        let uri = &params.text_document.uri;

        let doc = match self.documents.get(uri) {
            Some(d) => d,
            None => return Ok(None),
        };

        let sym_table = doc.symbol_table.as_ref().cloned().unwrap_or_default();
        let tokens = build_semantic_tokens(&doc.tokens, &sym_table);

        Ok(Some(SemanticTokensResult::Tokens(SemanticTokens {
            result_id: None,
            data: tokens,
        })))
    }

    async fn formatting(&self, params: DocumentFormattingParams) -> Result<Option<Vec<TextEdit>>> {
        let uri = &params.text_document.uri;

        let text = match self.get_text(uri) {
            Some(t) => t,
            None => return Ok(None),
        };

        let formatted = formatter::format(&text);

        if formatted == text {
            return Ok(Some(vec![]));
        }

        let line_count = text.lines().count() as u32;
        let last_line_len = text.lines().last().map(|l| l.len()).unwrap_or(0) as u32;

        Ok(Some(vec![TextEdit {
            range: Range::new(
                Position::new(0, 0),
                Position::new(line_count, last_line_len),
            ),
            new_text: formatted,
        }]))
    }

    async fn code_action(&self, params: CodeActionParams) -> Result<Option<CodeActionResponse>> {
        let uri = &params.text_document.uri;
        let mut actions: Vec<CodeActionOrCommand> = Vec::new();

        let diagnostics = params.context.diagnostics;

        for diag in &diagnostics {
            let msg = &diag.message;

            if msg.contains("Expected ';'") || msg.contains("semicolon") {
                let mut edits = std::collections::HashMap::new();
                edits.insert(
                    uri.clone(),
                    vec![TextEdit {
                        range: Range::new(diag.range.end, diag.range.end),
                        new_text: ";".to_string(),
                    }],
                );
                actions.push(CodeActionOrCommand::CodeAction(CodeAction {
                    title: "Add semicolon".to_string(),
                    kind: Some(CodeActionKind::QUICKFIX),
                    diagnostics: Some(vec![diag.clone()]),
                    edit: Some(WorkspaceEdit {
                        changes: Some(edits),
                        ..Default::default()
                    }),
                    ..Default::default()
                }));
            }

            if msg.contains("Undefined variable '") {
                let start = msg.find('\'').unwrap_or(0) + 1;
                let end = msg.rfind('\'').unwrap_or(msg.len());
                let var_name = &msg[start..end];
                let insert_line = diag.range.start.line;
                let mut edits = std::collections::HashMap::new();
                edits.insert(
                    uri.clone(),
                    vec![TextEdit {
                        range: Range::new(
                            Position::new(insert_line, 0),
                            Position::new(insert_line, 0),
                        ),
                        new_text: format!("var {} = 0;\n", var_name),
                    }],
                );
                actions.push(CodeActionOrCommand::CodeAction(CodeAction {
                    title: format!("Declare variable '{}'", var_name),
                    kind: Some(CodeActionKind::QUICKFIX),
                    diagnostics: Some(vec![diag.clone()]),
                    edit: Some(WorkspaceEdit {
                        changes: Some(edits),
                        ..Default::default()
                    }),
                    ..Default::default()
                }));
            }

            if msg.contains("Missing 'proc main()'") {
                let mut edits = std::collections::HashMap::new();
                edits.insert(
                    uri.clone(),
                    vec![TextEdit {
                        range: Range::new(Position::new(0, 0), Position::new(0, 0)),
                        new_text: "proc main() {\n}\n\n".to_string(),
                    }],
                );
                actions.push(CodeActionOrCommand::CodeAction(CodeAction {
                    title: "Add proc main() {}".to_string(),
                    kind: Some(CodeActionKind::QUICKFIX),
                    diagnostics: Some(vec![diag.clone()]),
                    edit: Some(WorkspaceEdit {
                        changes: Some(edits),
                        ..Default::default()
                    }),
                    ..Default::default()
                }));
            }
        }

        Ok(Some(actions))
    }

    async fn signature_help(&self, params: SignatureHelpParams) -> Result<Option<SignatureHelp>> {
        let uri = &params.text_document_position_params.text_document.uri;
        let pos = params.text_document_position_params.position;

        let doc = match self.documents.get(uri) {
            Some(d) => d,
            None => return Ok(None),
        };

        let text = doc.rope.to_string();
        let sym_table = match &doc.symbol_table {
            Some(s) => s,
            None => return Ok(None),
        };

        // Scan backwards from cursor to find function call context
        let lines: Vec<&str> = text.lines().collect();
        let line = lines.get(pos.line as usize).unwrap_or(&"");
        let char_pos = pos.character as usize;
        let before = &line[..char_pos.min(line.len())];

        // Count commas and find function name
        let mut depth = 0i32;
        let mut comma_count = 0u32;
        let mut fn_start = None;

        for (i, c) in before.chars().rev().enumerate() {
            match c {
                ')' => depth += 1,
                '(' => {
                    if depth == 0 {
                        fn_start = Some(char_pos - i - 1);
                        break;
                    }
                    depth -= 1;
                }
                ',' if depth == 0 => comma_count += 1,
                _ => {}
            }
        }

        let fn_end = match fn_start {
            Some(e) => e,
            None => return Ok(None),
        };
        let prefix = &before[..fn_end];
        let prefix = prefix.trim_end();
        let fn_name = match prefix.split_whitespace().last() {
            Some(n) => n,
            None => return Ok(None),
        };

        let sym = match sym_table.get(fn_name) {
            Some(s) => s,
            None => return Ok(None),
        };

        let param_labels: Vec<ParameterInformation> = sym.params.iter()
            .map(|(n, t)| ParameterInformation {
                label: ParameterLabel::Simple(format!("{}: {}", t.display(), n)),
                documentation: None,
            })
            .collect();

        let param_strs: Vec<String> = sym.params.iter()
            .map(|(n, t)| format!("{}: {}", t.display(), n))
            .collect();

        Ok(Some(SignatureHelp {
            signatures: vec![SignatureInformation {
                label: format!("proc {}({})", fn_name, param_strs.join(", ")),
                documentation: None,
                parameters: Some(param_labels),
                active_parameter: Some(comma_count),
            }],
            active_signature: Some(0),
            active_parameter: Some(comma_count),
        }))
    }

    async fn rename(&self, params: RenameParams) -> Result<Option<WorkspaceEdit>> {
        let uri = &params.text_document_position.text_document.uri;
        let pos = params.text_document_position.position;
        let new_name = params.new_name;

        let doc = match self.documents.get(uri) {
            Some(d) => d,
            None => return Ok(None),
        };

        let name = match ident_at_pos(&doc.tokens, &pos) {
            Some(n) => n.to_string(),
            None => return Ok(None),
        };

        let program = match &doc.ast {
            Some(p) => p,
            None => return Ok(None),
        };

        let ranges = find_refs_in_program(program, &name);
        if ranges.is_empty() {
            return Ok(None);
        }

        let edits: Vec<TextEdit> = ranges
            .into_iter()
            .map(|r| TextEdit { range: r, new_text: new_name.clone() })
            .collect();

        let mut changes = std::collections::HashMap::new();
        changes.insert(uri.clone(), edits);

        Ok(Some(WorkspaceEdit {
            changes: Some(changes),
            ..Default::default()
        }))
    }

    async fn inlay_hint(&self, params: InlayHintParams) -> Result<Option<Vec<InlayHint>>> {
        let uri = &params.text_document.uri;

        let doc = match self.documents.get(uri) {
            Some(d) => d,
            None => return Ok(None),
        };

        let program = match &doc.ast {
            Some(p) => p,
            None => return Ok(None),
        };

        let sym_table = match &doc.symbol_table {
            Some(s) => s,
            None => return Ok(None),
        };

        let mut hints: Vec<InlayHint> = Vec::new();

        for stmt in &program.stmts {
            collect_inlay_hints_stmt(stmt, sym_table, &mut hints);
        }

        Ok(Some(hints))
    }
}

fn collect_inlay_hints_stmt(
    stmt: &Stmt,
    sym_table: &crate::semantic::SymbolTable,
    out: &mut Vec<InlayHint>,
) {
    match stmt {
        Stmt::VarDecl { name, .. } => {
            if let Some(sym) = sym_table.get(&name.value) {
                if sym.ty != NestType::Unknown {
                    out.push(InlayHint {
                        position: name.span.end,
                        label: InlayHintLabel::String(format!(": {}", sym.ty.display())),
                        kind: Some(InlayHintKind::TYPE),
                        text_edits: None,
                        tooltip: None,
                        padding_left: Some(false),
                        padding_right: Some(false),
                        data: None,
                    });
                }
            }
        }
        Stmt::FnDecl { body, .. } => {
            for s in body {
                collect_inlay_hints_stmt(s, sym_table, out);
            }
        }
        Stmt::If { then_branch, else_branch, .. } => {
            for s in then_branch { collect_inlay_hints_stmt(s, sym_table, out); }
            if let Some(eb) = else_branch {
                for s in eb { collect_inlay_hints_stmt(s, sym_table, out); }
            }
        }
        Stmt::While { body, .. } | Stmt::For { body, .. } => {
            for s in body { collect_inlay_hints_stmt(s, sym_table, out); }
        }
        _ => {}
    }
}
