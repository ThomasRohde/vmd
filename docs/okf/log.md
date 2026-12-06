# VMD OKF Bundle Update Log

## 2026-12-06

- Created the complete 30-concept OKF v0.2 application knowledge bundle in `docs/okf/` covering every Rust module (`src/`, `shell-ext/`), installer script, GitHub Actions workflow, persistent JSON store, CLI subcommand, and MCP tool in VMD `v1.0.0`.
- Documented the Windows `TitleBar` `WindowControlArea::Drag` (`WM_NCLBUTTONDOWN(HTCAPTION)`) click-propagation fix in [GPUI Shell & Interactive Viewer](/systems/gpui-shell-and-viewer.md).
- Validated 100% index coverage, zero broken links, and zero citation warnings with `vmd okf validate docs/okf --strict`.
