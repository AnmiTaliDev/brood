// SPDX-FileCopyrightText: AnmiTaliDev <anmitalidev@nuros.org>
// SPDX-License-Identifier: GPL-3.0

use crate::ast::*;

pub fn format_program(program: &Program) -> String {
    let mut f = Formatter { output: String::new(), indent: 0 };
    for (i, stmt) in program.stmts.iter().enumerate() {
        if i > 0 && matches!(stmt, Stmt::FnDecl { .. }) {
            f.output.push('\n');
        }
        f.format_stmt(stmt);
    }
    if !f.output.ends_with('\n') {
        f.output.push('\n');
    }
    f.output
}

struct Formatter {
    output: String,
    indent: usize,
}

impl Formatter {
    fn pad(&self) -> String {
        "    ".repeat(self.indent)
    }

    fn format_stmt(&mut self, stmt: &Stmt) {
        match stmt {
            Stmt::FnDecl { name, params, body } => {
                let params_str: Vec<String> = params
                    .iter()
                    .map(|p| format!("{}: {}", p.ty.value, p.name.value))
                    .collect();
                self.output.push_str(&format!(
                    "{}proc {}({}) {{\n",
                    self.pad(),
                    name.value,
                    params_str.join(", ")
                ));
                self.indent += 1;
                for s in body {
                    self.format_stmt(s);
                }
                self.indent -= 1;
                self.output.push_str(&format!("{}}}\n", self.pad()));
            }

            Stmt::VarDecl { name, initializer } => {
                let expr = self.format_expr(initializer);
                self.output
                    .push_str(&format!("{}var {} = {};\n", self.pad(), name.value, expr));
            }

            Stmt::Assign { name, value } => {
                let expr = self.format_expr(value);
                self.output
                    .push_str(&format!("{}{} = {};\n", self.pad(), name.value, expr));
            }

            Stmt::If { condition, then_branch, else_branch } => {
                let cond = self.format_expr(condition);
                self.output
                    .push_str(&format!("{}if ({}) {{\n", self.pad(), cond));
                self.indent += 1;
                for s in then_branch {
                    self.format_stmt(s);
                }
                self.indent -= 1;
                if let Some(eb) = else_branch {
                    self.output
                        .push_str(&format!("{}}} else {{\n", self.pad()));
                    self.indent += 1;
                    for s in eb {
                        self.format_stmt(s);
                    }
                    self.indent -= 1;
                }
                self.output.push_str(&format!("{}}}\n", self.pad()));
            }

            Stmt::While { condition, body } => {
                let cond = self.format_expr(condition);
                self.output
                    .push_str(&format!("{}while ({}) {{\n", self.pad(), cond));
                self.indent += 1;
                for s in body {
                    self.format_stmt(s);
                }
                self.indent -= 1;
                self.output.push_str(&format!("{}}}\n", self.pad()));
            }

            Stmt::For { init, condition, increment, body } => {
                let init_str = init
                    .as_ref()
                    .map(|s| self.format_stmt_inline(s))
                    .unwrap_or_default();
                let cond_str = condition
                    .as_ref()
                    .map(|e| self.format_expr(e))
                    .unwrap_or_default();
                let incr_str = increment
                    .as_ref()
                    .map(|s| self.format_stmt_inline(s))
                    .unwrap_or_default();
                self.output.push_str(&format!(
                    "{}for ({}; {}; {}) {{\n",
                    self.pad(),
                    init_str,
                    cond_str,
                    incr_str
                ));
                self.indent += 1;
                for s in body {
                    self.format_stmt(s);
                }
                self.indent -= 1;
                self.output.push_str(&format!("{}}}\n", self.pad()));
            }

            Stmt::Return { value, .. } => match value {
                Some(v) => {
                    let expr = self.format_expr(v);
                    self.output
                        .push_str(&format!("{}return {};\n", self.pad(), expr));
                }
                None => {
                    self.output.push_str(&format!("{}return;\n", self.pad()));
                }
            },

            Stmt::Break { .. } => {
                self.output.push_str(&format!("{}break;\n", self.pad()));
            }

            Stmt::Continue { .. } => {
                self.output.push_str(&format!("{}continue;\n", self.pad()));
            }

            Stmt::ExprStmt(e) => {
                let expr = self.format_expr(e);
                self.output.push_str(&format!("{}{};\n", self.pad(), expr));
            }
        }
    }

    fn format_stmt_inline(&self, stmt: &Stmt) -> String {
        match stmt {
            Stmt::VarDecl { name, initializer } => {
                format!("var {} = {}", name.value, self.format_expr(initializer))
            }
            Stmt::Assign { name, value } => {
                format!("{} = {}", name.value, self.format_expr(value))
            }
            Stmt::ExprStmt(e) => self.format_expr(e),
            _ => String::new(),
        }
    }

    fn format_expr(&self, expr: &Expr) -> String {
        match expr {
            Expr::IntLit { value, .. } => value.to_string(),
            Expr::StrLit { value, .. } => format!("\"{}\"", escape_str(value)),
            Expr::BoolLit { value, .. } => value.to_string(),
            Expr::Null { .. } => "null".to_string(),
            Expr::Ident(s) => s.value.clone(),
            Expr::Binary { op, left, right, .. } => {
                let l = self.format_expr(left);
                let r = self.format_expr(right);
                let op_str = match op {
                    BinOp::Add => "+",
                    BinOp::Sub => "-",
                    BinOp::Mul => "*",
                    BinOp::Div => "/",
                    BinOp::Mod => "%",
                    BinOp::Lt => "<",
                    BinOp::Gt => ">",
                    BinOp::Le => "<=",
                    BinOp::Ge => ">=",
                    BinOp::Eq => "==",
                    BinOp::Ne => "!=",
                    BinOp::And => "&&",
                    BinOp::Or => "||",
                };
                format!("{} {} {}", l, op_str, r)
            }
            Expr::Unary { op, operand, .. } => {
                let inner = self.format_expr(operand);
                match op {
                    UnOp::Neg => format!("-{}", inner),
                    UnOp::Not => format!("!{}", inner),
                }
            }
            Expr::Call { name, args } => {
                let args_str: Vec<String> = args.iter().map(|a| self.format_expr(a)).collect();
                format!("{}({})", name.value, args_str.join(", "))
            }
            Expr::Len { arg, .. } => format!("len({})", self.format_expr(arg)),
            Expr::Str { arg, .. } => format!("str({})", self.format_expr(arg)),
            Expr::Int { arg, .. } => format!("int({})", self.format_expr(arg)),
            Expr::Index { array, index, .. } => {
                format!("{}[{}]", self.format_expr(array), self.format_expr(index))
            }
        }
    }
}

fn escape_str(s: &str) -> String {
    s.replace('\\', "\\\\")
        .replace('"', "\\\"")
        .replace('\n', "\\n")
        .replace('\t', "\\t")
}
