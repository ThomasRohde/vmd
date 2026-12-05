#![cfg_attr(
    all(not(debug_assertions), target_os = "windows"),
    windows_subsystem = "windows"
)]

mod app;
mod diagrams;
mod markdown;
mod state;
mod ui;

use std::path::PathBuf;
use std::time::Instant;

use gpui_kit::component::{Theme, ThemeMode, TitleBar};
use gpui_kit::*;

use crate::app::{LaunchTarget, VmdApp, bind_app_keys};
use crate::state::SessionState;

fn parse_launch_target() -> LaunchTarget {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.is_empty() {
        return LaunchTarget::Empty;
    }

    let mut files = Vec::new();
    let mut folder = None;

    for arg in args {
        if arg.starts_with("--") {
            continue;
        }
        let path = PathBuf::from(&arg);
        if path.is_dir() {
            folder = Some(path);
        } else {
            files.push(path);
        }
    }

    if !files.is_empty() {
        LaunchTarget::Files(files)
    } else if let Some(dir) = folder {
        LaunchTarget::Folder(dir)
    } else {
        LaunchTarget::Empty
    }
}

fn restore_window_bounds(session: &SessionState, cx: &App) -> WindowBounds {
    if let Some(saved) = session.window_bounds {
        let w = saved.width.clamp(640.0, 4096.0);
        let h = saved.height.clamp(420.0, 2400.0);
        // Guard against stale off-screen coordinates from disconnected monitors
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

fn main() {
    let startup_instant = Instant::now();
    let launch_target = parse_launch_target();
    let session = SessionState::load();

    gpui_kit::application()
        .with_assets(gpui_kit::assets::Assets)
        .run(move |cx| {
            gpui_kit::init(cx);
            bind_app_keys(cx);

            let theme_mode = if session.dark_mode {
                ThemeMode::Dark
            } else {
                ThemeMode::Light
            };
            Theme::change(theme_mode, None, cx);

            let window_bounds = restore_window_bounds(&session, cx);
            let options = WindowOptions {
                window_bounds: Some(window_bounds),
                titlebar: Some(TitlebarOptions {
                    title: Some("VMD — Fast Markdown Viewer & Editor".into()),
                    ..TitleBar::title_bar_options()
                }),
                focus: true,
                show: true,
                ..TitleBar::window_options()
            };

            let (_window_handle, app_entity) =
                gpui_kit::open_window(options, cx, move |window, cx| {
                    let entity = cx.new(|cx| {
                        VmdApp::new(launch_target, session, startup_instant, window, cx)
                    });
                    let weak = entity.downgrade();
                    window.on_window_should_close(cx, move |window, cx| {
                        if let Some(app) = weak.upgrade() {
                            app.update(cx, |this, _cx| {
                                this.save_session_sync(Some(window));
                            });
                        }
                        true
                    });
                    entity
                })
                .expect("failed to open VMD window");

            let _ = app_entity;
            cx.activate(true);
        });
}
