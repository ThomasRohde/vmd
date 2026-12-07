use std::io::Write;
use std::process::{Command, Stdio};

fn run_vmd(args: &[&str], stdin_bytes: Option<&[u8]>) -> (i32, Vec<u8>, String) {
    let bin = env!("CARGO_BIN_EXE_vmd");
    let mut cmd = Command::new(bin);
    cmd.args(args)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    if stdin_bytes.is_some() {
        cmd.stdin(Stdio::piped());
    } else {
        cmd.stdin(Stdio::null());
    }
    let mut child = cmd.spawn().expect("failed to spawn vmd binary");
    if let Some(bytes) = stdin_bytes {
        child
            .stdin
            .as_mut()
            .expect("stdin pipe")
            .write_all(bytes)
            .expect("write stdin");
    }
    let output = child.wait_with_output().expect("wait for vmd");
    let code = output.status.code().unwrap_or(-1);
    let stderr = String::from_utf8_lossy(&output.stderr).to_string();
    (code, output.stdout, stderr)
}

fn assert_no_bare_lf(bytes: &[u8], context: &str) {
    for (i, &b) in bytes.iter().enumerate() {
        if b == b'\n' {
            assert!(
                i > 0 && bytes[i - 1] == b'\r',
                "{context}: found bare LF at byte {i} in {:?}",
                String::from_utf8_lossy(bytes)
            );
        }
    }
}

#[test]
fn cli_section_frontmatter_and_tasks_work_over_stdin_preserving_bom_and_crlf() {
    // 1. Keep a Changelog over `-` stdin for all 5 section operations
    let head = "\u{feff}# Changelog\r\n\r\nRelease history.\r\n\r\n";
    let mid = "## [2.0.0]\r\n\r\n### Added\r\n- Core engine\r\n\r\n";
    let tail = "## [1.0.0]\r\n\r\n### Fixed\r\n- Initial bug\r\n";
    let changelog = format!("{head}{mid}{tail}");

    // --replace
    let (code, out, err) = run_vmd(
        &["section", "-", "2.0.0", "--replace", "### Added\n- Rewritten engine"],
        Some(changelog.as_bytes()),
    );
    assert_eq!(code, 0, "stderr: {err}");
    let text = String::from_utf8(out).unwrap();
    assert!(text.starts_with(head));
    assert!(text.ends_with(tail));
    assert!(text.contains("### Added\r\n- Rewritten engine"));
    assert_no_bare_lf(text.as_bytes(), "cli section --replace stdin");

    // --append
    let (code, out, err) = run_vmd(
        &["section", "-", "2.0.0", "--append", "### Fixed\n- Edge case"],
        Some(changelog.as_bytes()),
    );
    assert_eq!(code, 0, "stderr: {err}");
    let text = String::from_utf8(out).unwrap();
    assert!(text.starts_with(&format!("{head}## [2.0.0]\r\n\r\n### Added\r\n- Core engine")));
    assert!(text.ends_with(tail));
    assert_no_bare_lf(text.as_bytes(), "cli section --append stdin");

    // --prepend
    let (code, out, err) = run_vmd(
        &["section", "-", "2.0.0", "--prepend", "Highlights: zero breaking changes."],
        Some(changelog.as_bytes()),
    );
    assert_eq!(code, 0, "stderr: {err}");
    let text = String::from_utf8(out).unwrap();
    assert!(text.starts_with(&format!(
        "{head}## [2.0.0]\r\n\r\nHighlights: zero breaking changes.\r\n\r\n### Added\r\n- Core engine"
    )));
    assert!(text.ends_with(tail));
    assert_no_bare_lf(text.as_bytes(), "cli section --prepend stdin");

    // --insert-after
    let (code, out, err) = run_vmd(
        &[
            "section",
            "-",
            "2.0.0",
            "--insert-after",
            "## [1.5.0]\n\n### Changed\n- Bridge release",
        ],
        Some(changelog.as_bytes()),
    );
    assert_eq!(code, 0, "stderr: {err}");
    let text = String::from_utf8(out).unwrap();
    assert!(text.contains("## [1.5.0]\r\n\r\n### Changed\r\n- Bridge release\r\n\r\n## [1.0.0]"));
    assert!(text.starts_with(head));
    assert!(text.ends_with(tail));
    assert_no_bare_lf(text.as_bytes(), "cli section --insert-after stdin");

    // --delete
    let (code, out, err) = run_vmd(
        &["section", "-", "2.0.0", "--delete"],
        Some(changelog.as_bytes()),
    );
    assert_eq!(code, 0, "stderr: {err}");
    let text = String::from_utf8(out).unwrap();
    assert_eq!(text, format!("{head}{tail}"));
    assert_no_bare_lf(text.as_bytes(), "cli section --delete stdin");

    // 2. Multi-line YAML frontmatter over `-` stdin (`--set` and `--delete`)
    let fm_body = "# Spec\r\n\r\nUntouched body bytes.\r\n";
    let fm_src = format!(
        "\u{feff}---\r\ntitle: Gateway\r\nstatus: draft\r\nlegacy: drop-me\r\ntags:\r\n  - api\r\n  - rpc\r\ngenerated:\r\n  by: human:thomas\r\n  at: 2026-12-06\r\n---\r\n\r\n{fm_body}"
    );
    let (code, out, err) = run_vmd(
        &[
            "frontmatter",
            "-",
            "--set",
            "status=approved",
            "--delete",
            "legacy",
        ],
        Some(fm_src.as_bytes()),
    );
    assert_eq!(code, 0, "stderr: {err}");
    let text = String::from_utf8(out).unwrap();
    assert!(text.starts_with("\u{feff}---\r\n"));
    assert!(text.contains("status: approved\r\n"));
    assert!(!text.contains("legacy:"));
    assert!(text.contains("tags:\r\n  - api\r\n  - rpc\r\n"));
    assert!(text.contains("generated:\r\n  by: human:thomas\r\n  at: 2026-12-06\r\n"));
    assert!(text.ends_with(fm_body));
    assert_no_bare_lf(text.as_bytes(), "cli frontmatter stdin");

    // 3. TODO board over `-` stdin (`--toggle` and `--add --under`)
    let todo_prefix = "\u{feff}# TODO Board\r\n\r\n## Active\r\n\r\n";
    let todo_suffix = "\r\n\r\n## Backlog\r\n\r\n- [ ] Later item\r\n";
    let todo_src = format!("{todo_prefix}- [ ] First item\r\n- [ ] Second item{todo_suffix}");

    let (code, out, err) = run_vmd(&["tasks", "-", "--toggle", "0"], Some(todo_src.as_bytes()));
    assert_eq!(code, 0, "stderr: {err}");
    let toggled = String::from_utf8(out).unwrap();
    assert_eq!(
        toggled,
        format!("{todo_prefix}- [x] First item\r\n- [ ] Second item{todo_suffix}")
    );
    assert_no_bare_lf(toggled.as_bytes(), "cli tasks --toggle stdin");

    let (code, out, err) = run_vmd(
        &["tasks", "-", "--add", "Third item", "--under", "Active"],
        Some(toggled.as_bytes()),
    );
    assert_eq!(code, 0, "stderr: {err}");
    let added = String::from_utf8(out).unwrap();
    assert_eq!(
        added,
        format!("{todo_prefix}- [x] First item\r\n- [ ] Second item\r\n- [ ] Third item{todo_suffix}")
    );
    assert_no_bare_lf(added.as_bytes(), "cli tasks --add --under stdin");
}

#[test]
fn cli_file_mutations_rename_and_json_paths_are_consistent() {
    let dir = std::env::temp_dir().join(format!(
        "vmd_cli_e2e_mutations_{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join(".git")).unwrap();
    std::fs::create_dir_all(dir.join("docs")).unwrap();
    std::fs::create_dir_all(dir.join("external-plugins").join("hue")).unwrap();
    std::fs::create_dir_all(dir.join("App").join("bin").join("Debug")).unwrap();
    std::fs::create_dir_all(dir.join(".agents")).unwrap();

    std::fs::write(dir.join(".gitignore"), "[Bb]in/\n").unwrap();
    let dir_str = dir.to_string_lossy().to_string();

    let readme_path = dir.join("README.md");
    let todo_path = dir.join("TODO.md");
    let guide_old = dir.join("docs").join("old-setup.md");
    let guide_new = dir.join("docs").join("setup-guide.md");
    let plugin_cl = dir.join("external-plugins").join("hue").join("CHANGELOG.md");

    let readme_before = "\u{feff}# Project\r\n\r\nRead [Setup](docs/old-setup.md#install) and [[old-setup]].\r\n\r\n```md\r\n[keep](docs/old-setup.md)\r\n```\r\n";
    let todo_before = "\u{feff}# Board\r\n\r\n## Sprint\r\n\r\n- [ ] Task A\r\n\r\n## Done\r\n\r\n- [x] Task Z\r\n";
    let guide_before = "\u{feff}---\r\ntitle: Setup\r\nstatus: draft\r\ntags:\r\n  - install\r\n  - cli\r\n---\r\n\r\n# Setup\r\n\r\n## Install\r\n\r\nRun installer.\r\n";
    let cl_before = "# Changelog\r\n\r\n## [1.1.0]\r\n\r\n### Added\r\n- A\r\n\r\n## [1.0.0]\r\n\r\n### Added\r\n- B\r\n";

    std::fs::write(&readme_path, readme_before).unwrap();
    std::fs::write(&todo_path, todo_before).unwrap();
    std::fs::write(&guide_old, guide_before).unwrap();
    std::fs::write(&plugin_cl, cl_before).unwrap();
    // Ignored extras
    std::fs::write(
        dir.join("App").join("bin").join("Debug").join("README.md"),
        "# Build copy\n",
    )
    .unwrap();
    std::fs::write(dir.join(".agents").join("SKILL.md"), "# Agent skill\n").unwrap();

    // 1. Mutate file on disk with `frontmatter`, `section`, `tasks`
    let guide_old_str = guide_old.to_string_lossy().to_string();
    let (code, _, err) = run_vmd(
        &["frontmatter", &guide_old_str, "--set", "status=ready"],
        None,
    );
    assert_eq!(code, 0, "stderr: {err}");
    let after_fm = std::fs::read_to_string(&guide_old).unwrap();
    assert!(after_fm.starts_with("\u{feff}---\r\n"));
    assert!(after_fm.contains("status: ready\r\n"));
    assert!(after_fm.contains("tags:\r\n  - install\r\n  - cli\r\n"));
    assert_no_bare_lf(after_fm.as_bytes(), "disk frontmatter");

    let (code, _, err) = run_vmd(
        &["section", &guide_old_str, "Install", "--append", "Verify with `vmd --version`."],
        None,
    );
    assert_eq!(code, 0, "stderr: {err}");
    let after_sec = std::fs::read_to_string(&guide_old).unwrap();
    assert!(after_sec.starts_with("\u{feff}---\r\n"));
    assert!(after_sec.contains("Run installer.\r\n\r\nVerify with `vmd --version`.\r\n"));
    assert_no_bare_lf(after_sec.as_bytes(), "disk section");

    let todo_str = todo_path.to_string_lossy().to_string();
    let (code, _, err) = run_vmd(
        &["tasks", &todo_str, "--toggle", "0", "--add", "Task B", "--under", "Sprint"],
        None,
    );
    assert_eq!(code, 0, "stderr: {err}");
    let after_todo = std::fs::read_to_string(&todo_path).unwrap();
    assert!(after_todo.starts_with("\u{feff}# Board\r\n\r\n## Sprint\r\n\r\n- [x] Task A\r\n- [ ] Task B\r\n\r\n## Done\r\n\r\n- [x] Task Z\r\n"));
    assert_no_bare_lf(after_todo.as_bytes(), "disk tasks");

    // 2. Rename with link rewriting (`vmd rename ... --root <dir> --json`)
    let guide_new_str = guide_new.to_string_lossy().to_string();
    let (code, out, err) = run_vmd(
        &["rename", &guide_old_str, &guide_new_str, "--root", &dir_str, "--json"],
        None,
    );
    assert_eq!(code, 0, "stderr: {err}");
    let rename_json: serde_json::Value = serde_json::from_slice(&out).unwrap();
    assert_eq!(rename_json["file"], "docs/setup-guide.md");
    assert_eq!(rename_json["old_file"], "docs/old-setup.md");
    assert_eq!(rename_json["new_file"], "docs/setup-guide.md");
    assert_eq!(rename_json["links_updated"], 2);
    assert_eq!(rename_json["updated_files"], serde_json::json!(["README.md"]));

    let readme_after = std::fs::read_to_string(&readme_path).unwrap();
    assert_eq!(
        readme_after,
        "\u{feff}# Project\r\n\r\nRead [Setup](docs/setup-guide.md#install) and [[setup-guide]].\r\n\r\n```md\r\n[keep](docs/old-setup.md)\r\n```\r\n"
    );
    assert_no_bare_lf(readme_after.as_bytes(), "disk rename referring file");

    // 3. All directory commands agree on exact file count (4) and clean forward-slash `"file"` JSON keys
    let (code, val_out, err) = run_vmd(&["validate", &dir_str, "--json"], None);
    assert_eq!(code, 0, "stderr: {err}");
    let val_json: serde_json::Value = serde_json::from_slice(&val_out).unwrap();
    assert_eq!(val_json["files_checked"], 4);
    assert_eq!(val_json["errors"], 0);
    assert_eq!(val_json["warnings"], 0);

    let (code, ctx_out, err) = run_vmd(&["context", &dir_str, "--json"], None);
    assert_eq!(code, 0, "stderr: {err}");
    let ctx_json: serde_json::Value = serde_json::from_slice(&ctx_out).unwrap();
    assert_eq!(ctx_json["total_markdown_files"], 4);

    let (code, search_out, err) = run_vmd(&["search", &dir_str, "installer", "--json"], None);
    assert_eq!(code, 0, "stderr: {err}");
    let search_json: serde_json::Value = serde_json::from_slice(&search_out).unwrap();
    assert_eq!(search_json["files_scanned"], 4);
    assert_eq!(search_json["hits"][0]["file"], "docs/setup-guide.md");
    assert!(search_json["hits"][0].get("abs_path").is_none());

    let (code, graph_out, err) = run_vmd(&["graph", &dir_str, "--json"], None);
    assert_eq!(code, 0, "stderr: {err}");
    let graph_json: serde_json::Value = serde_json::from_slice(&graph_out).unwrap();
    assert_eq!(graph_json["nodes"].as_array().unwrap().len(), 4);
    assert_eq!(graph_json["broken_edges"], 0);

    let (code, bl_out, err) = run_vmd(&["backlinks", &guide_new_str, "--root", &dir_str, "--json"], None);
    assert_eq!(code, 0, "stderr: {err}");
    let bl_json: serde_json::Value = serde_json::from_slice(&bl_out).unwrap();
    assert_eq!(bl_json["file"], "docs/setup-guide.md");
    assert_eq!(bl_json["backlinks"][0]["file"], "README.md");

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn cli_export_standalone_html_with_diagrams_and_stdin() {
    let dir = std::env::temp_dir().join(format!(
        "vmd_cli_export_html_{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let src_md = dir.join("arch.md");
    let out_html = dir.join("out").join("arch.html");
    let md = "\
# Architecture

```mermaid
flowchart LR
    A[User] --> B[VMD]
```

```rust
let answer = 42;
```
";
    std::fs::write(&src_md, md).unwrap();

    let src_str = src_md.to_string_lossy().to_string();
    let out_str = out_html.to_string_lossy().to_string();
    let (code, stdout, stderr) = run_vmd(
        &[
            "export",
            &src_str,
            "--to",
            "html",
            "--out",
            &out_str,
            "--theme",
            "github",
            "--json",
        ],
        None,
    );
    assert_eq!(code, 0, "stderr: {stderr}");
    let json: serde_json::Value = serde_json::from_slice(&stdout).unwrap();
    assert_eq!(json["format"], "html");
    assert_eq!(json["diagrams_rendered"], 1);
    assert_eq!(json["diagrams_failed"], 0);
    assert!(out_html.is_file());

    let rendered = std::fs::read_to_string(&out_html).unwrap();
    assert!(rendered.starts_with("<!DOCTYPE html>"));
    assert!(rendered.contains("<svg"));
    assert!(rendered.contains("@media print"));
    assert!(rendered.contains("vmd-code-block"));

    // Stdin `-` export to stdout
    let (code, stdin_out, stderr) = run_vmd(&["export", "-", "--to", "html"], Some(b"# Stdin\n\nHello **world**.\n"));
    assert_eq!(code, 0, "stderr: {stderr}");
    let stdin_html = String::from_utf8(stdin_out).unwrap();
    assert!(stdin_html.starts_with("<!DOCTYPE html>"));
    assert!(stdin_html.contains("<strong>world</strong>"));

    let _ = std::fs::remove_dir_all(&dir);
}
