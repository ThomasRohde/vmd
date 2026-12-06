//! VS Code-style background Auto-Updater backed by GitHub Releases (`ThomasRohde/vmd`).
//!
//! - Uses native Windows `curl.exe` (Schannel TLS + OS Root CAs + corporate proxy support)
//!   on background threads so zero TLS crate bloat is added to the binary.
//! - Verifies downloaded `VMD-Setup-<version>-x64.exe` integrity against `SHA256SUMS.txt`
//!   using a self-contained FIPS 180-4 SHA-256 implementation.
//! - Applies updates silently (`/S`, zero UAC required) after saving the user's open tabs
//!   and session, then relaunches VMD right where the user left off.

use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::Command;

use serde::{Deserialize, Serialize};
use serde_json::Value;

pub const GITHUB_REPO: &str = "ThomasRohde/vmd";
pub const GITHUB_RELEASES_PAGE: &str = "https://github.com/ThomasRohde/vmd/releases";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReleaseUpdateInfo {
    pub version: String,
    pub tag_name: String,
    pub html_url: String,
    pub installer_name: String,
    pub installer_url: String,
    pub installer_size: u64,
    pub sha256_url: Option<String>,
    pub notes_excerpt: String,
    pub prerelease: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UpdateState {
    Idle,
    Checking {
        manual: bool,
    },
    UpToDate {
        version: String,
    },
    Available {
        info: ReleaseUpdateInfo,
    },
    Downloading {
        info: ReleaseUpdateInfo,
    },
    ReadyToInstall {
        info: ReleaseUpdateInfo,
        installer_path: PathBuf,
    },
    Applying {
        version: String,
    },
    Error {
        message: String,
    },
}

impl UpdateState {
    pub fn has_notification_badge(&self) -> bool {
        matches!(
            self,
            Self::Available { .. } | Self::ReadyToInstall { .. }
        )
    }
}

/// Queries GitHub Releases for the latest release of `ThomasRohde/vmd` and compares SemVer.
/// Returns `Ok(Some(info))` if a newer version than `current_version` is available.
pub fn check_for_updates_blocking(
    current_version: &str,
    include_prereleases: bool,
) -> Result<Option<ReleaseUpdateInfo>, String> {
    let api_url = if include_prereleases {
        format!("https://api.github.com/repos/{GITHUB_REPO}/releases?per_page=5")
    } else {
        format!("https://api.github.com/repos/{GITHUB_REPO}/releases/latest")
    };

    let body = http_get_text(&api_url)?;
    let parsed: Value =
        serde_json::from_str(&body).map_err(|e| format!("invalid GitHub API JSON: {e}"))?;

    // If the repo has zero published releases yet, GitHub `/releases/latest` returns 404 `{"message":"Not Found"}`.
    if parsed
        .get("message")
        .and_then(Value::as_str)
        .is_some_and(|m| m.eq_ignore_ascii_case("Not Found"))
    {
        return Ok(None);
    }

    let release_obj = if let Some(arr) = parsed.as_array() {
        let Some(first) = arr.first() else {
            return Ok(None);
        };
        first
    } else {
        &parsed
    };

    let Some(tag_name) = release_obj.get("tag_name").and_then(Value::as_str) else {
        return Ok(None);
    };
    let candidate_ver = tag_name.trim().trim_start_matches('v');
    if !is_newer_semver(current_version, candidate_ver) {
        return Ok(None);
    }

    let html_url = release_obj
        .get("html_url")
        .and_then(Value::as_str)
        .unwrap_or(GITHUB_RELEASES_PAGE)
        .to_string();
    let prerelease = release_obj
        .get("prerelease")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let raw_notes = release_obj
        .get("body")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim();
    let notes_excerpt = crate::state::review::compact_excerpt(raw_notes, 220);

    let assets = release_obj
        .get("assets")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();

    let mut installer_asset: Option<(String, String, u64)> = None;
    let mut sha256_url: Option<String> = None;

    for asset in &assets {
        let Some(name) = asset.get("name").and_then(Value::as_str) else {
            continue;
        };
        let Some(dl_url) = asset.get("browser_download_url").and_then(Value::as_str) else {
            continue;
        };
        let size = asset.get("size").and_then(Value::as_u64).unwrap_or(0);
        let lower = name.to_ascii_lowercase();
        if lower.ends_with(".exe") && lower.contains("setup") {
            installer_asset = Some((name.to_string(), dl_url.to_string(), size));
        } else if lower == "sha256sums.txt" || lower.ends_with(".sha256") {
            sha256_url = Some(dl_url.to_string());
        }
    }

    let Some((installer_name, installer_url, installer_size)) = installer_asset else {
        return Err(format!(
            "Release {tag_name} found, but Windows installer asset is still uploading"
        ));
    };

    Ok(Some(ReleaseUpdateInfo {
        version: candidate_ver.to_string(),
        tag_name: tag_name.to_string(),
        html_url,
        installer_name,
        installer_url,
        installer_size,
        sha256_url,
        notes_excerpt,
        prerelease,
    }))
}

/// Downloads `VMD-Setup-<version>-x64.exe` into `%TEMP%\vmd-updates\` and verifies its SHA-256 hash.
pub fn download_and_verify_update_blocking(info: &ReleaseUpdateInfo) -> Result<PathBuf, String> {
    let update_dir = std::env::temp_dir().join("vmd-updates");
    std::fs::create_dir_all(&update_dir)
        .map_err(|e| format!("failed to create temp update dir: {e}"))?;

    let dest_path = update_dir.join(&info.installer_name);
    let partial_path = update_dir.join(format!("{}.part", info.installer_name));

    // If an already-downloaded installer exists and passes SHA-256 verification, reuse it!
    if dest_path.is_file()
        && verify_installer_checksum(&dest_path, &info.installer_name, info.sha256_url.as_deref())
            .is_ok()
    {
        return Ok(dest_path);
    }

    http_download_file(&info.installer_url, &partial_path)?;

    if let Err(err) = verify_installer_checksum(
        &partial_path,
        &info.installer_name,
        info.sha256_url.as_deref(),
    ) {
        let _ = std::fs::remove_file(&partial_path);
        return Err(err);
    }

    if dest_path.exists() {
        let _ = std::fs::remove_file(&dest_path);
    }
    std::fs::rename(&partial_path, &dest_path)
        .map_err(|e| format!("failed to finalize downloaded installer: {e}"))?;

    Ok(dest_path)
}

fn verify_installer_checksum(
    file_path: &Path,
    installer_name: &str,
    sha256_url: Option<&str>,
) -> Result<(), String> {
    let actual_hash = sha256_file_hex(file_path)?;
    let Some(sums_url) = sha256_url else {
        return Ok(());
    };

    let sums_text = http_get_text(sums_url)?;
    let expected = parse_expected_sha256(&sums_text, installer_name)
        .ok_or_else(|| format!("`{installer_name}` missing from SHA256SUMS.txt"))?;

    if !actual_hash.eq_ignore_ascii_case(&expected) {
        return Err(format!(
            "SHA-256 checksum mismatch for `{installer_name}` (expected {expected}, got {actual_hash})"
        ));
    }
    Ok(())
}

pub fn parse_expected_sha256(sums_text: &str, file_name: &str) -> Option<String> {
    for line in sums_text.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let mut parts = trimmed.split_whitespace();
        let hash = parts.next()?;
        if hash.len() != 64 || !hash.chars().all(|c| c.is_ascii_hexdigit()) {
            continue;
        }
        if let Some(target) = parts.next() {
            let clean_target = target.trim_start_matches('*');
            if clean_target.eq_ignore_ascii_case(file_name) {
                return Some(hash.to_ascii_lowercase());
            }
        } else if sums_text.lines().count() == 1 {
            return Some(hash.to_ascii_lowercase());
        }
    }
    None
}

/// Spawns a detached helper script that waits for the current VMD PID to exit, runs the NSIS
/// installer silently (`/S`), logs diagnostics to `%TEMP%\vmd-updates\update.log`, cleans up
/// temporary files, and relaunches VMD.
pub fn spawn_silent_update_and_relaunch(installer_path: &Path, relaunch: bool) -> Result<(), String> {
    if !installer_path.is_file() {
        return Err(format!(
            "Downloaded installer not found at `{}`",
            installer_path.display()
        ));
    }

    let pid = std::process::id();
    let target_vmd_exe = resolve_installed_vmd_exe();
    let script_dir = installer_path
        .parent()
        .map(Path::to_path_buf)
        .unwrap_or_else(|| std::env::temp_dir().join("vmd-updates"));
    std::fs::create_dir_all(&script_dir)
        .map_err(|e| format!("failed to prepare update helper directory: {e}"))?;

    let script_path = script_dir.join("apply-update.ps1");
    let log_path = script_dir.join("update.log");
    let ps_script = build_update_helper_script(
        pid,
        installer_path,
        &target_vmd_exe,
        &log_path,
        &script_path,
        relaunch,
    );
    std::fs::write(&script_path, ps_script)
        .map_err(|e| format!("failed to write update helper script: {e}"))?;

    let mut cmd = Command::new("powershell.exe");
    cmd.args([
        "-NoProfile",
        "-NonInteractive",
        "-ExecutionPolicy",
        "Bypass",
        "-WindowStyle",
        "Hidden",
        "-File",
    ])
    .arg(&script_path)
    .stdin(std::process::Stdio::null())
    .stdout(std::process::Stdio::null())
    .stderr(std::process::Stdio::null());

    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // Note: Win32 forbids combining CREATE_NO_WINDOW with DETACHED_PROCESS.
        // CREATE_NO_WINDOW | CREATE_NEW_PROCESS_GROUP cleanly detaches from the parent
        // without creating a visible console window.
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
        cmd.creation_flags(CREATE_NO_WINDOW | CREATE_NEW_PROCESS_GROUP);
    }

    cmd.spawn()
        .map(|_| ())
        .map_err(|e| format!("failed to launch silent updater: {e}"))
}

fn build_update_helper_script(
    parent_pid: u32,
    installer_path: &Path,
    target_vmd_exe: &Path,
    log_path: &Path,
    script_path: &Path,
    relaunch: bool,
) -> String {
    let inst_escaped = installer_path.to_string_lossy().replace('\'', "''");
    let exe_escaped = target_vmd_exe.to_string_lossy().replace('\'', "''");
    let log_escaped = log_path.to_string_lossy().replace('\'', "''");
    let script_escaped = script_path.to_string_lossy().replace('\'', "''");

    let relaunch_block = if relaunch {
        format!(
            "if (Test-Path -LiteralPath '{exe_escaped}') {{\n\
             \x20   Log 'Relaunching updated VMD'\n\
             \x20   Start-Process -FilePath '{exe_escaped}'\n\
             }}\n"
        )
    } else {
        String::new()
    };

    format!(
        "$ErrorActionPreference = 'Continue'\n\
         $log = '{log_escaped}'\n\
         function Log($msg) {{ Add-Content -LiteralPath $log -Value \"$(Get-Date -Format o) $msg\" -ErrorAction SilentlyContinue }}\n\
         Log 'Updater helper started (waiting for PID {parent_pid})'\n\
         for ($i = 0; $i -lt 40; $i++) {{\n\
         \x20   if (-not (Get-Process -Id {parent_pid} -ErrorAction SilentlyContinue)) {{ break }}\n\
         \x20   Start-Sleep -Milliseconds 250\n\
         }}\n\
         Start-Sleep -Milliseconds 350\n\
         Log 'Running silent installer: {inst_escaped}'\n\
         $p = Start-Process -FilePath '{inst_escaped}' -ArgumentList '/S' -Wait -PassThru\n\
         Log \"Installer exited with code $($p.ExitCode)\"\n\
         if ($p.ExitCode -eq 0) {{\n\
         \x20   Remove-Item -LiteralPath '{inst_escaped}' -Force -ErrorAction SilentlyContinue\n\
         }}\n\
         {relaunch_block}\
         Remove-Item -LiteralPath '{script_escaped}' -Force -ErrorAction SilentlyContinue\n"
    )
}

fn resolve_installed_vmd_exe() -> PathBuf {
    if let Ok(cur) = std::env::current_exe() {
        if let Some(dir) = cur.parent()
            && dir
                .file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.eq_ignore_ascii_case("bin"))
            && let Some(up) = dir.parent()
        {
            let candidate = up.join("vmd.exe");
            if candidate.is_file() {
                return candidate;
            }
        }
        let lower = cur.to_string_lossy().to_ascii_lowercase();
        if !lower.contains("\\target\\") {
            return cur;
        }
    }
    dirs::data_local_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("Programs")
        .join("VMD")
        .join("vmd.exe")
}

// ============================================================================
// Native OS HTTPS Transport (`curl.exe` with Schannel TLS)
// ============================================================================

fn http_get_text(url: &str) -> Result<String, String> {
    let mut cmd = Command::new("curl.exe");
    cmd.args([
        "-fsSL",
        "--max-time",
        "15",
        "-H",
        "Accept: application/vnd.github+json",
        "-H",
        concat!("User-Agent: vmd-updater/", env!("CARGO_PKG_VERSION")),
        url,
    ]);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    let out = cmd
        .output()
        .map_err(|e| format!("failed to invoke curl.exe: {e}"))?;
    if !out.status.success() {
        let stderr = String::from_utf8_lossy(&out.stderr);
        // GitHub returns 404 before the very first release is published; handle gracefully
        if stderr.contains("404") {
            return Ok(r#"{"message":"Not Found"}"#.to_string());
        }
        return Err(format!("HTTPS request failed: {}", stderr.trim()));
    }
    String::from_utf8(out.stdout).map_err(|e| format!("invalid UTF-8 response: {e}"))
}

fn http_download_file(url: &str, dest: &Path) -> Result<(), String> {
    let mut cmd = Command::new("curl.exe");
    cmd.args([
        "-fSL",
        "--max-time",
        "180",
        "-H",
        concat!("User-Agent: vmd-updater/", env!("CARGO_PKG_VERSION")),
        "-o",
    ]);
    cmd.arg(dest);
    cmd.arg(url);

    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    let out = cmd
        .output()
        .map_err(|e| format!("failed to invoke curl.exe for download: {e}"))?;
    if !out.status.success() {
        let stderr = String::from_utf8_lossy(&out.stderr);
        return Err(format!("download failed: {}", stderr.trim()));
    }
    Ok(())
}

// ============================================================================
// SemVer Comparison (`MAJOR.MINOR.PATCH[-prerelease]`)
// ============================================================================

#[derive(Debug, PartialEq, Eq)]
struct ParsedSemVer<'a> {
    major: u64,
    minor: u64,
    patch: u64,
    pre: Option<&'a str>,
}

fn parse_semver(raw: &str) -> Option<ParsedSemVer<'_>> {
    let clean = raw.trim().trim_start_matches('v');
    let without_build = clean.split('+').next().unwrap_or(clean);
    let (core, pre) = match without_build.split_once('-') {
        Some((c, p)) => (c, Some(p)),
        None => (without_build, None),
    };
    let mut nums = core.split('.');
    let major = nums.next()?.parse::<u64>().ok()?;
    let minor = nums.next().unwrap_or("0").parse::<u64>().ok()?;
    let patch = nums.next().unwrap_or("0").parse::<u64>().ok()?;
    Some(ParsedSemVer {
        major,
        minor,
        patch,
        pre,
    })
}

pub fn is_newer_semver(current: &str, candidate: &str) -> bool {
    let (Some(cur), Some(cand)) = (parse_semver(current), parse_semver(candidate)) else {
        return false;
    };
    let cur_tuple = (cur.major, cur.minor, cur.patch);
    let cand_tuple = (cand.major, cand.minor, cand.patch);
    if cand_tuple != cur_tuple {
        return cand_tuple > cur_tuple;
    }
    match (cur.pre, cand.pre) {
        (Some(_), None) => true, // stable release supersedes pre-release of same version
        (None, Some(_)) => false,
        (Some(a), Some(b)) => b > a,
        (None, None) => false,
    }
}

// ============================================================================
// Self-Contained FIPS 180-4 SHA-256 Implementation (Zero Extra Crates)
// ============================================================================

const K256: [u32; 64] = [
    0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4,
    0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe,
    0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f,
    0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7,
    0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc,
    0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b,
    0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116,
    0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
    0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7,
    0xc67178f2,
];

struct Sha256 {
    state: [u32; 8],
    buf: [u8; 64],
    buf_len: usize,
    total_len: u64,
}

impl Sha256 {
    fn new() -> Self {
        Self {
            state: [
                0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c,
                0x1f83d9ab, 0x5be0cd19,
            ],
            buf: [0u8; 64],
            buf_len: 0,
            total_len: 0,
        }
    }

    fn update(&mut self, mut data: &[u8]) {
        self.total_len += data.len() as u64;
        if self.buf_len > 0 {
            let take = (64 - self.buf_len).min(data.len());
            self.buf[self.buf_len..self.buf_len + take].copy_from_slice(&data[..take]);
            self.buf_len += take;
            data = &data[take..];
            if self.buf_len == 64 {
                let block = self.buf;
                self.compress(&block);
                self.buf_len = 0;
            }
        }
        while data.len() >= 64 {
            let mut block = [0u8; 64];
            block.copy_from_slice(&data[..64]);
            self.compress(&block);
            data = &data[64..];
        }
        if !data.is_empty() {
            self.buf[..data.len()].copy_from_slice(data);
            self.buf_len = data.len();
        }
    }

    fn finalize_hex(mut self) -> String {
        let bit_len = self.total_len * 8;
        self.buf[self.buf_len] = 0x80;
        self.buf_len += 1;

        if self.buf_len > 56 {
            for b in &mut self.buf[self.buf_len..64] {
                *b = 0;
            }
            let block = self.buf;
            self.compress(&block);
            self.buf_len = 0;
        }
        for b in &mut self.buf[self.buf_len..56] {
            *b = 0;
        }
        self.buf[56..64].copy_from_slice(&bit_len.to_be_bytes());
        let final_block = self.buf;
        self.compress(&final_block);

        let mut out = String::with_capacity(64);
        for word in self.state {
            out.push_str(&format!("{word:08x}"));
        }
        out
    }

    fn compress(&mut self, block: &[u8; 64]) {
        let mut w = [0u32; 64];
        for (i, word) in w.iter_mut().take(16).enumerate() {
            let off = i * 4;
            *word = u32::from_be_bytes([block[off], block[off + 1], block[off + 2], block[off + 3]]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }

        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut h] = self.state;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let temp1 = h
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(K256[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let temp2 = s0.wrapping_add(maj);

            h = g;
            g = f;
            f = e;
            e = d.wrapping_add(temp1);
            d = c;
            c = b;
            b = a;
            a = temp1.wrapping_add(temp2);
        }

        self.state[0] = self.state[0].wrapping_add(a);
        self.state[1] = self.state[1].wrapping_add(b);
        self.state[2] = self.state[2].wrapping_add(c);
        self.state[3] = self.state[3].wrapping_add(d);
        self.state[4] = self.state[4].wrapping_add(e);
        self.state[5] = self.state[5].wrapping_add(f);
        self.state[6] = self.state[6].wrapping_add(g);
        self.state[7] = self.state[7].wrapping_add(h);
    }
}

#[cfg_attr(not(test), allow(dead_code))]
pub fn sha256_bytes_hex(bytes: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    hasher.finalize_hex()
}

pub fn sha256_file_hex(path: &Path) -> Result<String, String> {
    let mut file =
        std::fs::File::open(path).map_err(|e| format!("failed to open `{}`: {e}", path.display()))?;
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 65_536];
    loop {
        let n = file
            .read(&mut buf)
            .map_err(|e| format!("failed reading `{}`: {e}", path.display()))?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(hasher.finalize_hex())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sha256_matches_nist_vectors() {
        assert_eq!(
            sha256_bytes_hex(b""),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert_eq!(
            sha256_bytes_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert_eq!(
            sha256_bytes_hex(b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq"),
            "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1"
        );
    }

    #[test]
    fn semver_ordering_handles_releases_and_prereleases() {
        assert!(is_newer_semver("0.1.0", "v0.2.0"));
        assert!(is_newer_semver("0.2.0-rc.1", "0.2.0"));
        assert!(!is_newer_semver("0.2.0", "0.2.0-rc.2"));
        assert!(!is_newer_semver("0.2.0", "v0.2.0"));
        assert!(!is_newer_semver("0.3.0", "0.2.9"));
    }

    #[test]
    fn parses_sha256sums_manifest() {
        let sums = "9826d5bd56bb91e256d30f70e62263620d44752def0215fcb14dc481ec0924a5  VMD-Setup-0.2.0-x64.exe\n";
        assert_eq!(
            parse_expected_sha256(sums, "VMD-Setup-0.2.0-x64.exe").as_deref(),
            Some("9826d5bd56bb91e256d30f70e62263620d44752def0215fcb14dc481ec0924a5")
        );
    }

    #[test]
    fn builds_safe_detached_update_helper_script() {
        let script = build_update_helper_script(
            4242,
            Path::new(r"C:\Temp\vmd-updates\VMD-Setup-0.3.1-x64.exe"),
            Path::new(r"C:\Users\O'Brien\AppData\Local\Programs\VMD\vmd.exe"),
            Path::new(r"C:\Temp\vmd-updates\update.log"),
            Path::new(r"C:\Temp\vmd-updates\apply-update.ps1"),
            true,
        );
        assert!(script.contains("Get-Process -Id 4242"));
        assert!(script.contains("O''Brien"));
        assert!(script.contains("-ArgumentList '/S' -Wait -PassThru"));
        assert!(script.contains("Start-Process -FilePath 'C:\\Users\\O''Brien"));
    }
}
