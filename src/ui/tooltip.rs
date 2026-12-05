use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::{Action, AnyView, App, SharedString, Window};

/// Builds a GPUI Kit themed tooltip closure for any stateful element's `.tooltip(...)`.
pub fn tip(text: impl Into<SharedString>) -> impl Fn(&mut Window, &mut App) -> AnyView + 'static {
    let text: SharedString = text.into();
    move |window, cx| Tooltip::new(text.clone()).build(window, cx)
}

/// Builds a GPUI Kit themed tooltip closure that also renders the bound keyboard shortcut
/// for `action` right inside the tooltip popover.
pub fn tip_action<A: Action + Clone>(
    text: impl Into<SharedString>,
    action: A,
) -> impl Fn(&mut Window, &mut App) -> AnyView + 'static {
    let text: SharedString = text.into();
    move |window, cx| {
        Tooltip::new(text.clone())
            .action(&action, None)
            .build(window, cx)
    }
}
