pub mod actions;
mod agenda;
pub mod appearance;
mod availability;
mod bulk_delete;
pub mod categories;
pub mod day;
pub mod editor;
pub mod event_card;
mod filters;
mod gantt;
pub mod grid;
pub mod guidance;
pub mod history;
mod ical;
pub mod interaction;
mod month;
pub mod presentation;
mod report;
mod runtime;
mod settings_window;
pub mod sidebar;
mod spans;
pub mod state;
pub mod style;
pub mod surface;
mod tasks;
pub mod toolbar;
pub mod view;
pub mod week;
pub mod workspace;

use gpui_kit::component::{Root, TitleBar};
use gpui_kit::{
    App, AppContext as _, AsyncApp, Entity, Window, WindowBounds, WindowDecorations, WindowHandle,
    WindowOptions, px, size,
};

pub fn init(cx: &mut App) {
    appearance::register_themes(cx);
    runtime::init(cx);
    settings_window::init(cx);
    actions::bind(cx);
}

pub fn open_main_window(cx: &AsyncApp) -> gpui_kit::Task<gpui_kit::Result<WindowHandle<Root>>> {
    open_main_window_at(cx, None)
}

fn open_main_window_at(
    cx: &AsyncApp,
    bounds: Option<WindowBounds>,
) -> gpui_kit::Task<gpui_kit::Result<WindowHandle<Root>>> {
    let mut options = cx.update(|cx| main_window_options(cx));
    if let Some(bounds) = bounds {
        options.window_bounds = Some(bounds);
    }
    cx.open_window(options, mount_main_window)
}

pub fn close_main_window(window: &mut Window, cx: &mut App) {
    runtime::close_main_window(window, cx);
}

fn mount_main_window(window: &mut Window, cx: &mut App) -> Entity<Root> {
    window.set_window_title("Cadence");
    if let Some(view) = runtime::existing_main_view(cx) {
        mount_view(view, window, cx)
    } else {
        mount(window, cx)
    }
}

fn main_window_options(cx: &App) -> WindowOptions {
    WindowOptions {
        window_bounds: Some(WindowBounds::centered(None, size(px(1480.), px(880.)), cx)),
        window_min_size: Some(size(px(640.), px(480.))),
        window_decorations: Some(WindowDecorations::Client),
        app_id: Some(crate::APPLICATION_ID.to_owned()),
        ..TitleBar::window_options()
    }
}

pub fn mount(window: &mut Window, cx: &mut App) -> Entity<Root> {
    let view = cx.new(|cx| state::CadenceView::new(window, cx));
    mount_view(view, window, cx)
}

fn mount_view(view: Entity<state::CadenceView>, window: &mut Window, cx: &mut App) -> Entity<Root> {
    runtime::install(window.window_handle(), view.clone(), cx);
    window.on_window_should_close(cx, runtime::should_close_main_window);
    cx.new(|cx| Root::new(view, window, cx))
}
