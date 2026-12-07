//! PRD 99 step 5: owner-review gaps of `docs/validation/v-tools.md`.

mod common;

use std::path::Path;

use common::{TempDir, run, stdout, write};
use serde_json::{Value, json};

const MANIFEST: &str = r#"[workspace]
members = ["."]

[workspace.dependencies]
serde = "1.0"

[package]
name = "fixture"
version = "0.1.0"
edition = "2024"

[dependencies]
anyhow = "1"

[build-dependencies]
cc = "1.2"
"#;

fn edit(dir: &Path, old: &str, new: &str) -> Value {
    let input = json!({
        "session_id": "s1",
        "cwd": dir,
        "hook_event_name": "PreToolUse",
        "tool_name": "Edit",
        "tool_input": {
            "file_path": dir.join("Cargo.toml"),
            "old_string": old,
            "new_string": new
        }
    });
    let out = run(&["hook", "pre-edit-manifest"], dir, &input.to_string());
    assert_eq!(out.status.code(), Some(0));
    serde_json::from_str(&stdout(&out)).unwrap_or(Value::Null)
}

fn assert_denied(v: &Value, name: &str) {
    assert_eq!(v["hookSpecificOutput"]["permissionDecision"], "deny", "{v}");
    assert_eq!(
        v["hookSpecificOutput"]["permissionDecisionReason"],
        format!("use cargo add {name} after forge-tools crate-check {name}")
    );
}

fn dir(tag: &str) -> TempDir {
    let d = TempDir::new(tag);
    write(&d.path().join("Cargo.toml"), MANIFEST);
    write(&d.path().join("src/lib.rs"), "");
    d
}

/// 00-core-tools §3.5: `[workspace.dependencies]` is compared like `[dependencies]`.
#[test]
fn manifest_blocks_workspace_dependency_add_and_bump() {
    let d = dir("gap-ws");
    assert_denied(
        &edit(
            d.path(),
            "serde = \"1.0\"\n",
            "serde = \"1.0\"\nclap = \"4\"\n",
        ),
        "clap",
    );
    assert_denied(
        &edit(d.path(), "serde = \"1.0\"", "serde = \"1.1\""),
        "serde",
    );
}

/// 00-core-tools §3.5: `[build-dependencies]` is compared like `[dependencies]`.
#[test]
fn manifest_blocks_build_dependency_add_and_bump() {
    let d = dir("gap-build");
    assert_denied(
        &edit(
            d.path(),
            "cc = \"1.2\"\n",
            "cc = \"1.2\"\nbindgen = \"0.72\"\n",
        ),
        "bindgen",
    );
    assert_denied(&edit(d.path(), "cc = \"1.2\"", "cc = \"1.3\""), "cc");
}
