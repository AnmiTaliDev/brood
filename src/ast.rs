// SPDX-FileCopyrightText: AnmiTaliDev <anmitalidev@nuros.org>
// SPDX-License-Identifier: GPL-3.0

use tower_lsp::lsp_types::Position;

#[derive(Debug, Clone, PartialEq)]
pub struct Span {
    pub start: Position,
    pub end: Position,
}

impl Span {
    pub fn new(start: Position, end: Position) -> Self {
        Self { start, end }
    }
}

#[derive(Debug, Clone)]
pub struct Spanned<T> {
    pub value: T,
    pub span: Span,
}

impl<T> Spanned<T> {
    pub fn new(value: T, span: Span) -> Self {
        Self { value, span }
    }
}

#[derive(Debug, Clone)]
pub struct Param {
    pub ty: Spanned<String>,
    pub name: Spanned<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum BinOp {
    Add,
    Sub,
    Mul,
    Div,
    Mod,
    Lt,
    Gt,
    Le,
    Ge,
    Eq,
    Ne,
    And,
    Or,
}

#[derive(Debug, Clone, PartialEq)]
pub enum UnOp {
    Neg,
    Not,
}

pub type Block = Vec<Stmt>;

#[derive(Debug, Clone)]
pub enum Stmt {
    VarDecl {
        name: Spanned<String>,
        initializer: Expr,
    },
    Assign {
        name: Spanned<String>,
        value: Expr,
    },
    If {
        condition: Expr,
        then_branch: Block,
        else_branch: Option<Block>,
    },
    While {
        condition: Expr,
        body: Block,
    },
    For {
        init: Option<Box<Stmt>>,
        condition: Option<Expr>,
        increment: Option<Box<Stmt>>,
        body: Block,
    },
    Break {
        span: Span,
    },
    Continue {
        span: Span,
    },
    Return {
        value: Option<Expr>,
        span: Span,
    },
    FnDecl {
        name: Spanned<String>,
        params: Vec<Param>,
        body: Block,
    },
    ExprStmt(Expr),
}

#[derive(Debug, Clone)]
#[allow(dead_code)]
pub enum Expr {
    IntLit {
        value: i64,
        span: Span,
    },
    StrLit {
        value: String,
        span: Span,
    },
    BoolLit {
        value: bool,
        span: Span,
    },
    Null {
        span: Span,
    },
    Ident(Spanned<String>),
    Binary {
        op: BinOp,
        left: Box<Expr>,
        right: Box<Expr>,
        span: Span,
    },
    Unary {
        op: UnOp,
        operand: Box<Expr>,
        span: Span,
    },
    Call {
        name: Spanned<String>,
        args: Vec<Expr>,
    },
    Len {
        arg: Box<Expr>,
        span: Span,
    },
    Str {
        arg: Box<Expr>,
        span: Span,
    },
    Int {
        arg: Box<Expr>,
        span: Span,
    },
    Index {
        array: Box<Expr>,
        index: Box<Expr>,
        span: Span,
    },
}

impl Expr {
    pub fn span(&self) -> Span {
        match self {
            Expr::IntLit { span, .. } => span.clone(),
            Expr::StrLit { span, .. } => span.clone(),
            Expr::BoolLit { span, .. } => span.clone(),
            Expr::Null { span } => span.clone(),
            Expr::Ident(s) => s.span.clone(),
            Expr::Binary { span, .. } => span.clone(),
            Expr::Unary { span, .. } => span.clone(),
            Expr::Call { name, .. } => name.span.clone(),
            Expr::Len { span, .. } => span.clone(),
            Expr::Str { span, .. } => span.clone(),
            Expr::Int { span, .. } => span.clone(),
            Expr::Index { span, .. } => span.clone(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct Program {
    pub stmts: Vec<Stmt>,
}
