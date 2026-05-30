// SPDX-FileCopyrightText: AnmiTaliDev <anmitalidev@nuros.org>
// SPDX-License-Identifier: GPL-3.0

use std::collections::HashMap;
use tower_lsp::lsp_types::{Diagnostic, DiagnosticSeverity, Position, Range};
use crate::ast::*;

#[derive(Debug, Clone, PartialEq)]
pub enum NestType {
    Int,
    String,
    Bool,
    Void,
    Unknown,
}

impl NestType {
    pub fn display(&self) -> &str {
        match self {
            NestType::Int => "int",
            NestType::String => "string",
            NestType::Bool => "bool",
            NestType::Void => "void",
            NestType::Unknown => "unknown",
        }
    }

    pub fn from_str(s: &str) -> Self {
        match s {
            "int" => NestType::Int,
            "string" => NestType::String,
            "bool" => NestType::Bool,
            _ => NestType::Unknown,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum SymbolKind {
    Variable,
    Function,
    Parameter,
    BuiltIn,
}

#[derive(Debug, Clone)]
#[allow(dead_code)]
pub struct SymbolInfo {
    pub kind: SymbolKind,
    pub ty: NestType,
    pub def_span: Span,
    pub refs: Vec<Span>,
    pub params: Vec<(String, NestType)>,
}

pub type SymbolTable = HashMap<String, SymbolInfo>;

#[derive(Debug)]
pub struct SemanticResult {
    pub symbol_table: SymbolTable,
    pub diagnostics: Vec<Diagnostic>,
}

pub struct Analyzer {
    scopes: Vec<HashMap<String, SymbolInfo>>,
    diagnostics: Vec<Diagnostic>,
    loop_depth: usize,
    in_function: bool,
}

fn builtin_symbols() -> HashMap<String, SymbolInfo> {
    let mut m = HashMap::new();
    let builtins = vec![
        ("print",    NestType::Void,   vec![("content", NestType::String)]),
        ("println",  NestType::Void,   vec![("content", NestType::String)]),
        ("printn",   NestType::Void,   vec![("n", NestType::Int)]),
        ("strlen",   NestType::Int,    vec![("s", NestType::String)]),
        ("memcpy",   NestType::Void,   vec![("dest", NestType::Int), ("src", NestType::Int), ("count", NestType::Int)]),
        ("concat",   NestType::String, vec![("a", NestType::String), ("b", NestType::String)]),
        ("open",     NestType::Int,    vec![("path", NestType::String)]),
        ("read",     NestType::Int,    vec![("fd", NestType::Int), ("buf", NestType::Int)]),
        ("write",    NestType::Int,    vec![("fd", NestType::Int), ("content", NestType::String)]),
        ("delete",   NestType::Void,   vec![("path", NestType::String)]),
        ("sbrk",     NestType::Int,    vec![("increment", NestType::Int)]),
        ("read_byte", NestType::Int,   vec![("offset", NestType::Int)]),
        ("write_byte", NestType::Void, vec![("offset", NestType::Int), ("value", NestType::Int)]),
        ("spawn",    NestType::Int,    vec![]),
    ];

    for (name, ret, params) in builtins {
        let dummy = Span::new(Position::new(0, 0), Position::new(0, 0));
        m.insert(name.to_string(), SymbolInfo {
            kind: SymbolKind::BuiltIn,
            ty: ret,
            def_span: dummy,
            refs: Vec::new(),
            params: params.into_iter().map(|(n, t)| (n.to_string(), t)).collect(),
        });
    }
    m
}

impl Analyzer {
    pub fn new() -> Self {
        let global_scope = builtin_symbols();
        // keyword-builtins: len, str, int — handled in expression analysis
        Self {
            scopes: vec![global_scope],
            diagnostics: Vec::new(),
            loop_depth: 0,
            in_function: false,
        }
    }

    fn push_scope(&mut self) {
        self.scopes.push(HashMap::new());
    }

    fn pop_scope(&mut self) {
        self.scopes.pop();
    }

    fn lookup(&self, name: &str) -> Option<&SymbolInfo> {
        for scope in self.scopes.iter().rev() {
            if let Some(sym) = scope.get(name) {
                return Some(sym);
            }
        }
        None
    }

    fn lookup_mut(&mut self, name: &str) -> Option<&mut SymbolInfo> {
        for scope in self.scopes.iter_mut().rev() {
            if scope.contains_key(name) {
                return scope.get_mut(name);
            }
        }
        None
    }

    fn current_scope_mut(&mut self) -> &mut HashMap<String, SymbolInfo> {
        self.scopes.last_mut().unwrap()
    }

    fn define(&mut self, name: String, info: SymbolInfo) {
        self.current_scope_mut().insert(name, info);
    }

    fn error(&mut self, message: String, span: &Span) {
        self.diagnostics.push(make_diag(message, span, DiagnosticSeverity::ERROR));
    }

    fn warning(&mut self, message: String, span: &Span) {
        self.diagnostics.push(make_diag(message, span, DiagnosticSeverity::WARNING));
    }

    pub fn analyze(&mut self, program: &Program) -> SemanticResult {
        // First pass: collect function declarations
        for stmt in &program.stmts {
            if let Stmt::FnDecl { name, params, .. } = stmt {
                if self.lookup(&name.value).map(|s| s.kind == SymbolKind::BuiltIn).unwrap_or(false) {
                    self.error(
                        format!("Function '{}' shadows a built-in", name.value),
                        &name.span,
                    );
                    continue;
                }
                if self.current_scope_mut().contains_key(&name.value) {
                    self.error(
                        format!("Duplicate function declaration '{}'", name.value),
                        &name.span,
                    );
                    continue;
                }
                let param_types: Vec<(String, NestType)> = params
                    .iter()
                    .map(|p| (p.name.value.clone(), NestType::from_str(&p.ty.value)))
                    .collect();
                self.define(name.value.clone(), SymbolInfo {
                    kind: SymbolKind::Function,
                    ty: NestType::Unknown,
                    def_span: name.span.clone(),
                    refs: Vec::new(),
                    params: param_types,
                });
            }
        }

        // Check that main exists
        let has_main = program.stmts.iter().any(|s| {
            if let Stmt::FnDecl { name, params, .. } = s {
                name.value == "main" && params.is_empty()
            } else {
                false
            }
        });
        if !has_main {
            let dummy = Span::new(Position::new(0, 0), Position::new(0, 1));
            self.error("Missing 'proc main()' entry point".to_string(), &dummy);
        }

        // Second pass: analyze bodies
        for stmt in &program.stmts {
            self.analyze_stmt(stmt);
        }

        let flat: SymbolTable = self.scopes[0].clone();
        SemanticResult {
            symbol_table: flat,
            diagnostics: self.diagnostics.clone(),
        }
    }

    fn analyze_block(&mut self, block: &Block) {
        self.push_scope();
        for stmt in block {
            self.analyze_stmt(stmt);
        }
        self.pop_scope();
    }

    fn analyze_stmt(&mut self, stmt: &Stmt) {
        match stmt {
            Stmt::FnDecl { name: _, params, body } => {
                let was_in_fn = self.in_function;
                self.in_function = true;
                self.push_scope();

                for param in params {
                    if self.current_scope_mut().contains_key(&param.name.value) {
                        self.error(
                            format!("Duplicate parameter '{}'", param.name.value),
                            &param.name.span,
                        );
                        continue;
                    }
                    let ty = NestType::from_str(&param.ty.value);
                    self.define(param.name.value.clone(), SymbolInfo {
                        kind: SymbolKind::Parameter,
                        ty,
                        def_span: param.name.span.clone(),
                        refs: Vec::new(),
                        params: Vec::new(),
                    });

                    if param.name.value.chars().next().map(|c| c.is_uppercase()).unwrap_or(false) {
                        self.warning(
                            format!("Parameter '{}' starts with uppercase (convention: use lowercase)", param.name.value),
                            &param.name.span,
                        );
                    }
                }

                for s in body {
                    self.analyze_stmt(s);
                }

                self.pop_scope();
                self.in_function = was_in_fn;
            }

            Stmt::VarDecl { name, initializer } => {
                let ty = self.analyze_expr(initializer);
                if self.current_scope_mut().contains_key(&name.value) {
                    self.error(
                        format!("Duplicate variable declaration '{}'", name.value),
                        &name.span,
                    );
                } else {
                    self.define(name.value.clone(), SymbolInfo {
                        kind: SymbolKind::Variable,
                        ty,
                        def_span: name.span.clone(),
                        refs: Vec::new(),
                        params: Vec::new(),
                    });
                }
                if name.value.chars().next().map(|c| c.is_uppercase()).unwrap_or(false) {
                    self.warning(
                        format!("Variable '{}' starts with uppercase (convention: use lowercase)", name.value),
                        &name.span,
                    );
                }
            }

            Stmt::Assign { name, value } => {
                let _ty = self.analyze_expr(value);
                if self.lookup(&name.value).is_none() {
                    self.error(format!("Undefined variable '{}'", name.value), &name.span);
                } else {
                    if let Some(sym) = self.lookup_mut(&name.value) {
                        sym.refs.push(name.span.clone());
                    }
                }
            }

            Stmt::If { condition, then_branch, else_branch } => {
                self.analyze_expr(condition);
                self.analyze_block(then_branch);
                if let Some(eb) = else_branch {
                    self.analyze_block(eb);
                }
            }

            Stmt::While { condition, body } => {
                self.analyze_expr(condition);
                self.loop_depth += 1;
                self.analyze_block(body);
                self.loop_depth -= 1;
            }

            Stmt::For { init, condition, increment, body } => {
                self.push_scope();
                if let Some(init_stmt) = init {
                    self.analyze_stmt(init_stmt);
                }
                if let Some(cond) = condition {
                    self.analyze_expr(cond);
                }
                if let Some(inc) = increment {
                    self.analyze_stmt(inc);
                }
                self.loop_depth += 1;
                for s in body {
                    self.analyze_stmt(s);
                }
                self.loop_depth -= 1;
                self.pop_scope();
            }

            Stmt::Break { span } => {
                if self.loop_depth == 0 {
                    self.error("'break' outside of loop".to_string(), span);
                }
            }

            Stmt::Continue { span } => {
                if self.loop_depth == 0 {
                    self.error("'continue' outside of loop".to_string(), span);
                }
            }

            Stmt::Return { value, span } => {
                if !self.in_function {
                    self.error("'return' outside of function".to_string(), span);
                }
                if let Some(v) = value {
                    self.analyze_expr(v);
                }
            }

            Stmt::ExprStmt(expr) => {
                self.analyze_expr(expr);
            }
        }
    }

    fn analyze_expr(&mut self, expr: &Expr) -> NestType {
        match expr {
            Expr::IntLit { .. } => {
                NestType::Int
            }
            Expr::StrLit { .. } => NestType::String,
            Expr::BoolLit { .. } => NestType::Bool,
            Expr::Null { .. } => NestType::Unknown,

            Expr::Ident(s) => {
                match self.lookup(&s.value) {
                    Some(sym) => {
                        let ty = sym.ty.clone();
                        if let Some(sym_mut) = self.lookup_mut(&s.value) {
                            sym_mut.refs.push(s.span.clone());
                        }
                        ty
                    }
                    None => {
                        self.error(format!("Undefined variable '{}'", s.value), &s.span);
                        NestType::Unknown
                    }
                }
            }

            Expr::Binary { op, left, right, span } => {
                let lt = self.analyze_expr(left);
                let rt = self.analyze_expr(right);

                // Division by zero warning
                if *op == BinOp::Div {
                    if let Expr::IntLit { value: 0, .. } = right.as_ref() {
                        self.warning("Division by zero".to_string(), span);
                    }
                }

                match op {
                    BinOp::Add => {
                        match (&lt, &rt) {
                            (NestType::Int, NestType::Int) => NestType::Int,
                            (NestType::String, NestType::String) => NestType::String,
                            (NestType::Unknown, _) | (_, NestType::Unknown) => NestType::Unknown,
                            _ => {
                                self.error(
                                    format!("Operator '+' requires int+int or string+string, got {}+{}", lt.display(), rt.display()),
                                    span,
                                );
                                NestType::Unknown
                            }
                        }
                    }
                    BinOp::Sub | BinOp::Mul | BinOp::Div | BinOp::Mod => {
                        match (&lt, &rt) {
                            (NestType::Int, NestType::Int) => NestType::Int,
                            (NestType::Unknown, _) | (_, NestType::Unknown) => NestType::Unknown,
                            _ => {
                                self.error(
                                    format!("Arithmetic operator requires int operands, got {}·{}", lt.display(), rt.display()),
                                    span,
                                );
                                NestType::Unknown
                            }
                        }
                    }
                    BinOp::Lt | BinOp::Gt | BinOp::Le | BinOp::Ge => {
                        match (&lt, &rt) {
                            (NestType::Int, NestType::Int) => NestType::Bool,
                            (NestType::Unknown, _) | (_, NestType::Unknown) => NestType::Bool,
                            _ => {
                                self.error(
                                    format!("Comparison requires int operands, got {}·{}", lt.display(), rt.display()),
                                    span,
                                );
                                NestType::Bool
                            }
                        }
                    }
                    BinOp::Eq | BinOp::Ne => {
                        if lt != rt && lt != NestType::Unknown && rt != NestType::Unknown {
                            self.error(
                                format!("Equality comparison requires same types, got {}·{}", lt.display(), rt.display()),
                                span,
                            );
                        }
                        NestType::Bool
                    }
                    BinOp::And | BinOp::Or => {
                        match (&lt, &rt) {
                            (NestType::Bool, NestType::Bool) => NestType::Bool,
                            (NestType::Unknown, _) | (_, NestType::Unknown) => NestType::Bool,
                            _ => {
                                self.error(
                                    format!("Logical operator requires bool operands, got {}·{}", lt.display(), rt.display()),
                                    span,
                                );
                                NestType::Bool
                            }
                        }
                    }
                }
            }

            Expr::Unary { op, operand, span } => {
                let ty = self.analyze_expr(operand);
                match op {
                    UnOp::Neg => {
                        if ty != NestType::Int && ty != NestType::Unknown {
                            self.error(format!("Unary '-' requires int, got {}", ty.display()), span);
                        }
                        NestType::Int
                    }
                    UnOp::Not => {
                        if ty != NestType::Bool && ty != NestType::Unknown {
                            self.error(format!("Unary '!' requires bool, got {}", ty.display()), span);
                        }
                        NestType::Bool
                    }
                }
            }

            Expr::Call { name, args } => {
                for arg in args {
                    self.analyze_expr(arg);
                }
                match self.lookup(&name.value) {
                    Some(sym) => {
                        let param_count = sym.params.len();
                        let ty = sym.ty.clone();
                        // For variadic (spawn) skip arity check
                        if name.value != "spawn" && args.len() != param_count {
                            self.error(
                                format!(
                                    "Function '{}' expects {} argument(s), got {}",
                                    name.value, param_count, args.len()
                                ),
                                &name.span,
                            );
                        }
                        if let Some(sym_mut) = self.lookup_mut(&name.value) {
                            sym_mut.refs.push(name.span.clone());
                        }
                        ty
                    }
                    None => {
                        self.warning(format!("Undefined function '{}'", name.value), &name.span);
                        NestType::Unknown
                    }
                }
            }

            Expr::Len { arg, .. } => {
                self.analyze_expr(arg);
                NestType::Int
            }
            Expr::Str { arg, .. } => {
                self.analyze_expr(arg);
                NestType::String
            }
            Expr::Int { arg, .. } => {
                self.analyze_expr(arg);
                NestType::Int
            }
            Expr::Index { array, index, .. } => {
                self.analyze_expr(array);
                self.analyze_expr(index);
                NestType::Unknown
            }
        }
    }
}

fn make_diag(message: String, span: &Span, severity: DiagnosticSeverity) -> Diagnostic {
    Diagnostic {
        range: Range::new(span.start, span.end),
        severity: Some(severity),
        source: Some("brood".to_string()),
        message,
        ..Default::default()
    }
}

pub fn analyze(program: &Program) -> SemanticResult {
    let mut analyzer = Analyzer::new();
    analyzer.analyze(program)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lexer::Lexer;
    use crate::parser::Parser;

    fn run(src: &str) -> SemanticResult {
        let mut lexer = Lexer::new(src);
        let (tokens, _) = lexer.tokenize();
        let mut parser = Parser::new(tokens);
        let program = parser.parse_program();
        analyze(&program)
    }

    #[test]
    fn test_undefined_variable() {
        let result = run("proc main() { var y = x + 1; }");
        let errors: Vec<_> = result.diagnostics.iter()
            .filter(|d| d.severity == Some(DiagnosticSeverity::ERROR))
            .collect();
        assert!(errors.iter().any(|d| d.message.contains("Undefined variable 'x'")));
    }

    #[test]
    fn test_missing_main() {
        let result = run("proc foo() { }");
        let errors: Vec<_> = result.diagnostics.iter()
            .filter(|d| d.severity == Some(DiagnosticSeverity::ERROR))
            .collect();
        assert!(errors.iter().any(|d| d.message.contains("main")));
    }

    #[test]
    fn test_duplicate_function() {
        let result = run("proc main() { } proc main() { }");
        let errors: Vec<_> = result.diagnostics.iter()
            .filter(|d| d.severity == Some(DiagnosticSeverity::ERROR))
            .collect();
        assert!(errors.iter().any(|d| d.message.contains("Duplicate function")));
    }

    #[test]
    fn test_break_outside_loop() {
        let result = run("proc main() { break; }");
        let errors: Vec<_> = result.diagnostics.iter()
            .filter(|d| d.severity == Some(DiagnosticSeverity::ERROR))
            .collect();
        assert!(errors.iter().any(|d| d.message.contains("break")));
    }

    #[test]
    fn test_valid_program() {
        let result = run("proc main() { var x = 1 + 2; }");
        let errors: Vec<_> = result.diagnostics.iter()
            .filter(|d| d.severity == Some(DiagnosticSeverity::ERROR))
            .collect();
        assert!(errors.is_empty(), "unexpected errors: {:?}", errors);
    }
}
