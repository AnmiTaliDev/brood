// SPDX-FileCopyrightText: AnmiTaliDev <anmitalidev@nuros.org>
// SPDX-License-Identifier: GPL-3.0

//! Integration test: spawn the server and verify diagnostics for an undefined variable.

use std::io::{BufRead, BufReader, Write};
use std::process::{Command, Stdio};

fn lsp_request(id: u64, method: &str, params: serde_json::Value) -> String {
    let body = serde_json::json!({
        "jsonrpc": "2.0",
        "id": id,
        "method": method,
        "params": params,
    })
    .to_string();
    format!("Content-Length: {}\r\n\r\n{}", body.len(), body)
}

fn lsp_notification(method: &str, params: serde_json::Value) -> String {
    let body = serde_json::json!({
        "jsonrpc": "2.0",
        "method": method,
        "params": params,
    })
    .to_string();
    format!("Content-Length: {}\r\n\r\n{}", body.len(), body)
}

fn read_message(reader: &mut impl BufRead) -> serde_json::Value {
    let mut content_length: usize = 0;
    loop {
        let mut line = String::new();
        reader.read_line(&mut line).unwrap();
        let trimmed = line.trim();
        if trimmed.is_empty() {
            break;
        }
        if let Some(rest) = trimmed.strip_prefix("Content-Length: ") {
            content_length = rest.parse().unwrap();
        }
    }
    let mut buf = vec![0u8; content_length];
    use std::io::Read as _;
    reader.read_exact(&mut buf).unwrap();
    serde_json::from_slice(&buf).unwrap()
}

#[test]
#[ignore = "requires compiled binary; run with --ignored after cargo build"]
fn test_undefined_variable_diagnostic() {
    let binary = env!("CARGO_BIN_EXE_brood");

    let mut child = Command::new(binary)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .expect("failed to spawn brood");

    let mut stdin = child.stdin.take().unwrap();
    let stdout = child.stdout.take().unwrap();
    let mut reader = BufReader::new(stdout);

    // initialize
    let init = lsp_request(
        1,
        "initialize",
        serde_json::json!({
            "processId": null,
            "rootUri": null,
            "capabilities": {}
        }),
    );
    stdin.write_all(init.as_bytes()).unwrap();
    let _init_resp = read_message(&mut reader);

    // initialized
    let notif = lsp_notification("initialized", serde_json::json!({}));
    stdin.write_all(notif.as_bytes()).unwrap();

    // didOpen with undefined variable
    let source = "proc main() { var y = x + 1; }";
    let did_open = lsp_notification(
        "textDocument/didOpen",
        serde_json::json!({
            "textDocument": {
                "uri": "file:///test.nest",
                "languageId": "nest",
                "version": 1,
                "text": source,
            }
        }),
    );
    stdin.write_all(did_open.as_bytes()).unwrap();

    // Read publishDiagnostics notification
    let msg = read_message(&mut reader);
    assert_eq!(msg["method"], "textDocument/publishDiagnostics");

    let diags = &msg["params"]["diagnostics"];
    let arr = diags.as_array().expect("diagnostics should be array");
    assert!(!arr.is_empty(), "expected at least one diagnostic");

    let has_undef = arr.iter().any(|d| {
        d["message"].as_str().map(|m| m.contains("Undefined variable 'x'")).unwrap_or(false)
    });
    assert!(has_undef, "expected 'Undefined variable x' diagnostic, got: {:?}", arr);

    let line = arr.iter()
        .find(|d| d["message"].as_str().map(|m| m.contains("Undefined variable 'x'")).unwrap_or(false))
        .map(|d| d["range"]["start"]["line"].as_u64().unwrap_or(99));
    assert_eq!(line, Some(0), "diagnostic should be on line 0");

    child.kill().ok();
}
