#![cfg_attr(
    all(not(debug_assertions), target_os = "windows"),
    windows_subsystem = "windows"
)]

mod app;
mod cli;
mod diagrams;
mod markdown;
mod state;
mod tray;
mod ui;

use std::time::Instant;

use gpui_kit::component::{Theme, ThemeMode, TitleBar};
use gpui_kit::*;

use crate::app::{VmdApp, bind_app_keys};
use crate::cli::{CliOutcome, handle_cli_args};
use crate::state::{SessionState, VmdSettings};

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

fn main() {
    let startup_instant = Instant::now();
    let args: Vec<String> = std::env::args().skip(1).collect();

    // Fast headless CLI dispatch — executes and exits before touching GPU / GPUI!
    let gui_opts = match handle_cli_args(&args) {
        CliOutcome::Exit(code) => std::process::exit(code),
        CliOutcome::LaunchGui(opts) => opts,
    };

    let settings = VmdSettings::load();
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
                        VmdApp::new(gui_opts, settings, session, startup_instant, window, cx)
                    });
                    let weak = entity.downgrade();
                    window.on_window_should_close(cx, move |window, cx| {
                        if let Some(app) = weak.upgrade() {
                            app.update(cx, |this, _cx| {
                                this.flush_autosave_sync();
                                this.save_session_sync(Some(window));
                            });
                        }
                        crate::tray::cleanup_tray();
                        true
                    });
                    entity
                })
                .expect("failed to open VMD window");

            let _ = app_entity;
            cx.activate(true);
        });
}
