//! Thin Windows console launcher installed as `<VMD>\bin\vmd.exe` on User `PATH`.
//!
//! - For headless CLI & MCP subcommands (`mcp`, `mcp-config`, `present`, `status`, `review`,
//!   `inspect`, `outline`, `section`, `frontmatter`, `validate`, `render-diagram`, `tasks`,
//!   `search`, `graph`, `context`, `query`, `history`, `settings`, `help`, `version`), runs
//!   the parent `vmd.exe` synchronously with inherited stdin/stdout/stderr and propagates its
//!   exact exit code — ideal for PowerShell, MCP hosts, CI, and AI agents like Antigravity.
//! - For GUI launches (`vmd`, `vmd README.md`, `vmd . --mode split`), spawns the
//!   parent `vmd.exe` detached and returns immediately with zero console hang.

use std::path::PathBuf;
use std::process::{Command, Stdio};

fn is_headless_cli(args: &[String]) -> bool {
    let Some(first) = args.first().map(String::as_str) else {
        return false;
    };
    if matches!(
        first,
        "-h" | "--help"
            | "help"
            | "-V"
            | "--version"
            | "version"
            | "mcp"
            | "mcp-config"
            | "present"
            | "status"
            | "review"
            | "inspect"
            | "outline"
            | "section"
            | "frontmatter"
            | "validate"
            | "render-diagram"
            | "export"
            | "tasks"
            | "search"
            | "graph"
            | "backlinks"
            | "rename"
            | "okf"
            | "context"
            | "query"
            | "history"
            | "settings"
            | "update"
            | "context-menu"
    ) {
        return true;
    }
    args.iter()
        .any(|a| a == "-h" || a == "--help" || a == "-V" || a == "--version")
}

fn find_vmd_exe() -> PathBuf {
    if let Ok(exe) = std::env::current_exe() {
        // Installed layout: <VMD>\bin\vmd.exe -> <VMD>\vmd.exe
        if let Some(parent) = exe.parent() {
            let up = parent.parent().map(|p| p.join("vmd.exe"));
            if let Some(candidate) = up
                && candidate.is_file()
            {
                return candidate;
            }
            // Dev layout: target\release\vmd-cli.exe -> target\release\vmd.exe
            let sibling = parent.join("vmd.exe");
            if sibling.is_file() && sibling != exe {
                return sibling;
            }
        }
    }
    PathBuf::from("vmd.exe")
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let vmd_exe = find_vmd_exe();

    if is_headless_cli(&args) {
        let status = Command::new(&vmd_exe)
            .args(&args)
            .stdin(Stdio::inherit())
            .stdout(Stdio::inherit())
            .stderr(Stdio::inherit())
            .status();
        match status {
            Ok(s) => std::process::exit(s.code().unwrap_or(1)),
            Err(err) => {
                eprintln!("vmd: failed to launch `{}`: {err}", vmd_exe.display());
                std::process::exit(1);
            }
        }
    } else {
        match Command::new(&vmd_exe)
            .args(&args)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
        {
            Ok(_) => std::process::exit(0),
            Err(err) => {
                eprintln!("vmd: failed to launch `{}`: {err}", vmd_exe.display());
                std::process::exit(1);
            }
        }
    }
}
