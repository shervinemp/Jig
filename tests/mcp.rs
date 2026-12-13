//! End-to-end test of the MCP stdio server (`skillbuild serve`).

use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};

use serde_json::Value;

fn examples_root() -> String {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("examples")
        .canonicalize()
        .unwrap()
        .to_string_lossy()
        .to_string()
}

#[test]
fn mcp_stdio_roundtrip() {
    let exe = env!("CARGO_BIN_EXE_skillbuild");
    let mut child = Command::new(exe)
        .arg("serve")
        .arg(examples_root())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();

    let requests = [
        r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2024-11-05","_meta":{"skillbuild/session-ctx":{"ctxVersion":"1.0","model":{"reasoning_tier":"standard"}}}}}"#,
        r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#,
        r#"{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"search_skills","arguments":{"query":"owasp"}}}"#,
        r#"{"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"load_skill","arguments":{"name":"owasp-api","params":{"strictness":"high"}}}}"#,
        r#"{"jsonrpc":"2.0","id":5,"method":"tools/call","params":{"name":"load_skill","arguments":{"name":"api-security-audit"}}}"#,
        r#"{"jsonrpc":"2.0","id":6,"method":"tools/call","params":{"name":"load_skill","arguments":{"name":"api-security-audit","params":{"framework":"fastapi"}}}}"#,
    ];
    {
        let mut stdin = child.stdin.take().unwrap();
        for request in requests {
            writeln!(stdin, "{request}").unwrap();
        }
    } // EOF: the server finishes and exits

    let output = child.wait_with_output().unwrap();
    assert!(output.status.success());
    let text = String::from_utf8(output.stdout).unwrap();
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(lines.len(), 5, "notifications get no response: {text}");

    let init: Value = serde_json::from_str(lines[0]).unwrap();
    assert_eq!(init["result"]["serverInfo"]["name"], "skillbuild");
    assert!(init["result"]["capabilities"]["tools"].is_object());

    let search: Value = serde_json::from_str(lines[1]).unwrap();
    let payload = search["result"]["content"][0]["text"].as_str().unwrap();
    assert!(payload.contains("owasp-api"));

    let load: Value = serde_json::from_str(lines[2]).unwrap();
    let markdown = load["result"]["content"][0]["text"].as_str().unwrap();
    assert!(markdown.contains("**high** strictness"));

    let bad: Value = serde_json::from_str(lines[3]).unwrap();
    assert_eq!(bad["result"]["isError"], true);
    let error = bad["result"]["content"][0]["text"].as_str().unwrap();
    assert!(error.contains("E_PARAM_INVALID"));
    assert!(error.contains("params.framework"));

    let ctx_load: Value = serde_json::from_str(lines[4]).unwrap();
    let markdown = ctx_load["result"]["content"][0]["text"].as_str().unwrap();
    assert!(markdown.contains("Follow this exact sequence per file"));
}
