use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use crate::diagrams::DiagramRenderResult;

use super::rasterize_svg_to_png;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum ExternalOutputKind {
    #[default]
    Svg,
    Png,
}

/// Declarative external CLI dialect plugin manifest loaded from `<config_dir>/vmd/plugins/*.json`.
/// Only loaded when the user explicitly opts in via Settings -> `Dialects & Plugins` ->
/// `External CLI Dialect Plugins`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExternalDialectPlugin {
    pub name: String,
    pub fences: Vec<String>,
    pub command: String,
    #[serde(default)]
    pub args: Vec<String>,
    #[serde(default)]
    pub output: ExternalOutputKind,
    #[serde(default = "default_timeout_ms")]
    pub timeout_ms: u64,
}

fn default_timeout_ms() -> u64 {
    5000
}

pub fn plugins_dir() -> Option<PathBuf> {
    dirs::config_dir().map(|d| d.join("vmd").join("plugins"))
}

/// Loads all valid `*.json` plugin manifests when `enabled == true`.
/// When `enabled == false`, performs zero disk I/O and returns an empty list.
pub fn load_external_plugins(enabled: bool) -> Vec<ExternalDialectPlugin> {
    if !enabled {
        return Vec::new();
    }
    let Some(dir) = plugins_dir() else {
        return Vec::new();
    };
    load_external_plugins_from(&dir)
}

pub fn load_external_plugins_from(dir: &std::path::Path) -> Vec<ExternalDialectPlugin> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut plugins = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) != Some("json") {
            continue;
        }
        let Ok(raw) = std::fs::read_to_string(&path) else {
            continue;
        };
        if let Ok(mut plugin) = serde_json::from_str::<ExternalDialectPlugin>(&raw) {
            plugin.fences = plugin
                .fences
                .into_iter()
                .map(|f| f.trim().to_ascii_lowercase())
                .filter(|f| !f.is_empty())
                .collect();
            plugin.timeout_ms = plugin.timeout_ms.clamp(500, 30_000);
            if !plugin.name.trim().is_empty()
                && !plugin.command.trim().is_empty()
                && !plugin.fences.is_empty()
            {
                plugins.push(plugin);
            }
        }
    }
    plugins.sort_by(|a, b| a.name.cmp(&b.name));
    plugins
}

pub fn find_external_plugin(fence_lang: &str, enabled: bool) -> Option<ExternalDialectPlugin> {
    if !enabled {
        return None;
    }
    let key = fence_lang.split_whitespace().next()?.to_ascii_lowercase();
    load_external_plugins(true)
        .into_iter()
        .find(|p| p.fences.iter().any(|f| f == &key))
}

fn run_plugin_bytes(
    plugin: &ExternalDialectPlugin,
    source: &str,
    dark_mode: bool,
) -> Result<Vec<u8>, String> {
    // Spawn directly via Command::new (never through cmd.exe or /bin/sh).
    let mut cmd = Command::new(&plugin.command);
    cmd.args(&plugin.args)
        .env("VMD_THEME", if dark_mode { "dark" } else { "light" })
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }

    let mut child = cmd
        .spawn()
        .map_err(|e| format!("Failed to start dialect plugin `{}` ({}): {e}", plugin.name, plugin.command))?;

    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(source.as_bytes());
    }

    let deadline = Instant::now() + Duration::from_millis(plugin.timeout_ms);
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) => {
                if Instant::now() >= deadline {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(format!(
                        "Dialect plugin `{}` timed out after {} ms",
                        plugin.name, plugin.timeout_ms
                    ));
                }
                std::thread::sleep(Duration::from_millis(15));
            }
            Err(e) => {
                let _ = child.kill();
                return Err(format!("Dialect plugin `{}` failed: {e}", plugin.name));
            }
        }
    }

    let output = child
        .wait_with_output()
        .map_err(|e| format!("Failed to read plugin output: {e}"))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
        return Err(if stderr.is_empty() {
            format!(
                "Dialect plugin `{}` exited with status {}",
                plugin.name, output.status
            )
        } else {
            format!("Dialect plugin `{}` error: {stderr}", plugin.name)
        });
    }

    if output.stdout.is_empty() {
        return Err(format!("Dialect plugin `{}` returned empty output", plugin.name));
    }
    Ok(output.stdout)
}

pub fn render_external_plugin_svg(
    plugin: &ExternalDialectPlugin,
    source: &str,
    dark_mode: bool,
) -> Result<String, String> {
    if plugin.output != ExternalOutputKind::Svg {
        return Err(format!(
            "Dialect plugin `{}` outputs PNG, not SVG",
            plugin.name
        ));
    }
    let bytes = run_plugin_bytes(plugin, source, dark_mode)?;
    String::from_utf8(bytes)
        .map_err(|e| format!("Dialect plugin `{}` emitted non-UTF-8 SVG: {e}", plugin.name))
}

pub fn render_external_plugin_png(
    plugin: &ExternalDialectPlugin,
    source: &str,
    dark_mode: bool,
    scale: f32,
) -> Result<DiagramRenderResult, String> {
    match plugin.output {
        ExternalOutputKind::Svg => {
            let svg = render_external_plugin_svg(plugin, source, dark_mode)?;
            rasterize_svg_to_png(&svg, scale, 8.0)
        }
        ExternalOutputKind::Png => {
            let png_bytes = run_plugin_bytes(plugin, source, dark_mode)?;
            let (w, h) = read_png_dims(&png_bytes).unwrap_or((800, 400));
            let s = scale.clamp(1.0, 4.0);
            Ok(DiagramRenderResult {
                png_bytes,
                logical_width: (w as f32 / s).max(60.0),
                logical_height: (h as f32 / s).max(40.0),
            })
        }
    }
}

fn read_png_dims(bytes: &[u8]) -> Option<(u32, u32)> {
    const PNG_SIG: &[u8; 8] = b"\x89PNG\r\n\x1a\n";
    if bytes.len() < 24 || &bytes[..8] != PNG_SIG {
        return None;
    }
    let w = u32::from_be_bytes([bytes[16], bytes[17], bytes[18], bytes[19]]);
    let h = u32::from_be_bytes([bytes[20], bytes[21], bytes[22], bytes[23]]);
    Some((w, h))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loads_declarative_plugin_manifest_from_directory() {
        let dir = std::env::temp_dir().join("vmd_external_plugin_manifest_test");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();

        let manifest = r#"{
            "name": "d2",
            "fences": ["d2", "D2Lang"],
            "command": "d2",
            "args": ["-", "-"],
            "output": "svg",
            "timeout_ms": 4000
        }"#;
        std::fs::write(dir.join("d2.json"), manifest).unwrap();

        let plugins = load_external_plugins_from(&dir);
        assert_eq!(plugins.len(), 1);
        assert_eq!(plugins[0].name, "d2");
        assert_eq!(plugins[0].fences, vec!["d2", "d2lang"]);
        assert_eq!(plugins[0].output, ExternalOutputKind::Svg);
        assert_eq!(plugins[0].timeout_ms, 4000);

        // Disabled by default returns empty
        assert!(load_external_plugins(false).is_empty());

        let _ = std::fs::remove_dir_all(&dir);
    }
}
