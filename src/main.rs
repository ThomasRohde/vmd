#![cfg_attr(
    all(not(debug_assertions), target_os = "windows"),
    windows_subsystem = "windows"
)]

mod app;
mod cli;
mod clipboard_img;
mod diagrams;
mod dialects;
mod editor_tools;
mod export;
mod git;
mod query;
mod ipc;
mod markdown;
mod mcp;
mod shell_menu;
mod slides;
mod state;
mod tray;
mod ui;
mod updater;
mod vault_ops;
mod workspace;
mod writing;

use std::sync::{Arc, Mutex};

use gpui_kit::component::{Theme, ThemeMode, TitleBar};
use gpui_kit::*;

use crate::app::{LaunchTarget, VmdApp, bind_app_keys};
use crate::cli::{CliOutcome, GuiLaunchOptions, handle_cli_args};
use crate::ipc::{IpcRequest, IpcResponse, start_ipc_server, try_send_ipc};
use crate::state::{SessionState, VmdSettings, normalize_path};

fn restore_window_bounds(session: &SessionState, cx: &App) -> WindowBounds {
    if let Some(saved) = session.window_bounds {
        let w = saved.width.clamp(640.0, 4096.0);
        let h = saved.height.clamp(420.0, 2400.0);
        let x = saved.x.clamp(-100.0, 3840.0);
        let y = saved.y.clamp(0.0, 2160.0);
        let bounds = Bounds::new(point(px(x), px(y)), size(px(w), px(h)));
        if saved.maximized {
            WindowBounds::Maximized(bounds)
        } else {
            WindowBounds::Windowed(bounds)
        }
    } else {
        WindowBounds::Windowed(Bounds::centered(None, size(px(1280.), px(820.)), cx))
    }
}

/// If a warm VMD sidecar instance is already running (even minimized to the system tray),
/// hand off the launch target over localhost IPC in <2ms and exit immediately.
fn try_handoff_to_running_instance(opts: &GuiLaunchOptions) -> bool {
    let (files, folder) = match &opts.target {
        LaunchTarget::Files(paths) => (paths.iter().map(|p| normalize_path(p)).collect(), None),
        LaunchTarget::Folder(dir) => (Vec::new(), Some(normalize_path(dir))),
        LaunchTarget::Empty => (Vec::new(), None),
    };

    let req = IpcRequest::Present {
        files,
        folder,
        section: opts.section.clone(),
        line: opts.line,
        mode: opts.mode,
        dark_mode: opts.dark_mode,
        sidebar_open: opts.sidebar_open,
        open_settings: opts.open_settings,
        follow_agent: opts.follow_agent,
        always_on_top: opts.always_on_top,
        zen_mode: opts.zen_mode,
        focus: true,
    };

    matches!(try_send_ipc(&req, true), Some(IpcResponse::Ok { .. }))
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();

    // Fast headless CLI & MCP dispatch — executes and exits before touching GPU / GPUI!
    let gui_opts = match handle_cli_args(&args) {
        CliOutcome::Exit(code) => std::process::exit(code),
        CliOutcome::LaunchGui(opts) => opts,
    };

    let settings = VmdSettings::load();
    if !gui_opts.new_window && settings.single_instance && try_handoff_to_running_instance(&gui_opts)
    {
        std::process::exit(0);
    }

    let (ipc_rx, ipc_guard) = match start_ipc_server() {
        Some((rx, guard)) => (Some(rx), Arc::new(Mutex::new(Some(guard)))),
        None => (None, Arc::new(Mutex::new(None))),
    };

    let session = SessionState::load();
    let effective_dark = gui_opts.dark_mode.unwrap_or(settings.dark_mode);

    gpui_kit::application()
        .with_assets(gpui_kit::assets::Assets)
        .run(move |cx| {
            gpui_kit::init(cx);
            bind_app_keys(cx);

            let theme_mode = if effective_dark {
                ThemeMode::Dark
            } else {
                ThemeMode::Light
            };
            Theme::change(theme_mode, None, cx);

            let window_bounds = restore_window_bounds(&session, cx);
            let options = WindowOptions {
                window_bounds: Some(window_bounds),
                titlebar: Some(TitlebarOptions {
                    title: Some("VMD — Native Markdown & Agentic Sidecar".into()),
                    ..TitleBar::title_bar_options()
                }),
                focus: true,
                show: true,
                ..TitleBar::window_options()
            };

            let guard_for_close = ipc_guard.clone();
            let (_window_handle, app_entity) =
                gpui_kit::open_window(options, cx, move |window, cx| {
                    let entity = cx.new(|cx| {
                        VmdApp::new(
                            gui_opts,
                            settings,
                            session,
                            ipc_rx,
                            window,
                            cx,
                        )
                    });
                    let weak = entity.downgrade();
                    window.on_window_should_close(cx, move |window, cx| {
                        if let Some(app) = weak.upgrade() {
                            app.update(cx, |this, _cx| {
                                this.flush_autosave_sync();
                                this.save_session_sync(Some(window));
                            });
                        }
                        if let Ok(mut slot) = guard_for_close.lock()
                            && let Some(g) = slot.take()
                        {
                            g.cleanup();
                        }
                        crate::tray::shutdown_tray();
                        true
                    });
                    entity
                })
                .expect("failed to open VMD window");

            let _ = app_entity;
            cx.activate(true);
        });
}
