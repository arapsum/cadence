use gpui_kit::component::WindowExt as _;
use gpui_kit::{AnyWindowHandle, App, AppContext, BorrowAppContext, Global, Subscription, Window};

use super::state::{BackupOperation, CadenceView};

const SAVE_IN_PROGRESS_MESSAGE: &str =
    "Cadence is still saving. Try closing again when the save finishes.";

#[derive(Default)]
struct MainWindowRegistry {
    handle: Option<AnyWindowHandle>,
    opening: bool,
    pending_notifications: Vec<String>,
    view: Option<gpui_kit::Entity<CadenceView>>,
    #[allow(dead_code)]
    close_subscription: Option<Subscription>,
}

impl Global for MainWindowRegistry {}

/// Installs integrations that belong to the application lifetime rather than a
/// particular main-window entity.
pub(super) fn init(cx: &mut App) {
    if cx.has_global::<MainWindowRegistry>() {
        return;
    }

    cx.set_global(MainWindowRegistry::default());
    cx.on_system_notification_response(|response, app| {
        let tag = response.tag.to_string();
        present_main_window(Some(&tag), app);
    });

    let close_subscription = cx.on_window_closed(|cx, closed_window_id| {
        cx.update_global::<MainWindowRegistry, _>(|registry, _| {
            if registry
                .handle
                .is_some_and(|handle| handle.window_id() == closed_window_id)
            {
                registry.handle = None;
            }
        });
    });
    cx.update_global::<MainWindowRegistry, _>(|registry, _| {
        registry.close_subscription = Some(close_subscription);
    });

    #[cfg(all(target_os = "linux", not(test)))]
    install_tray(cx);
}

/// Installs application-level integrations that need to outlive a single view
/// render by registering the current main window with the application registry.
pub(super) fn install(window: AnyWindowHandle, view: gpui_kit::Entity<CadenceView>, cx: &mut App) {
    cx.update_global::<MainWindowRegistry, _>(|registry, _| {
        registry.handle = Some(window);
        registry.view = Some(view);
    });
}

pub(super) fn existing_main_view(cx: &App) -> Option<gpui_kit::Entity<CadenceView>> {
    cx.try_global::<MainWindowRegistry>()
        .and_then(|registry| registry.view.clone())
}

fn current_main_window<C: AppContext>(
    cx: &C,
) -> Option<(AnyWindowHandle, gpui_kit::Entity<CadenceView>)> {
    cx.read_global(|registry: &MainWindowRegistry, _| registry.handle.zip(registry.view.clone()))
}

/// A tray click or reminder arrives from outside the Wayland surface.
/// GNOME can leave a minimized window hidden after activation. A quick
/// restore can also precede the Wayland suspended event, so check focus
/// and remount an inactive calendar without waiting for that event.
fn present_main_window(notification: Option<&str>, cx: &mut App) {
    let registry = cx.global_mut::<MainWindowRegistry>();
    if let Some(tag) = notification {
        registry.pending_notifications.push(tag.to_owned());
    }
    if registry.opening {
        return;
    }

    let mut replacement = None;
    if let Some((handle, view)) = current_main_window(cx) {
        let result = handle.update(cx, |_, window, cx| {
            // A dialog or file picker may contain unsaved work and is
            // bound to this native window. Keep its original surface.
            if !window.is_window_active()
                && !window.has_active_dialog(cx)
                && !window.has_active_sheet(cx)
                && view.read(cx).backup_operation == BackupOperation::Idle
            {
                return Some(window.window_bounds());
            }
            activate_and_deliver(window, &view, cx);
            None
        });
        match result {
            Ok(None) => return,
            Ok(Some(bounds)) => replacement = Some((handle, bounds)),
            Err(_) => {}
        }
    }

    cx.global_mut::<MainWindowRegistry>().opening = true;
    cx.spawn(async move |cx| {
        let result = super::open_main_window_at(cx, replacement.map(|(_, bounds)| bounds)).await;
        cx.update(|cx| {
            cx.global_mut::<MainWindowRegistry>().opening = false;
            if let Err(error) = result {
                eprintln!("Cadence could not reopen the main window: {error:#}");
                return;
            }
            // Only retire the old window once its replacement has mounted.
            if let Some((old, _)) = replacement {
                let _ = old.update(cx, |_, window, _| window.remove_window());
            }
            if let Some((window, view)) = current_main_window(cx) {
                let _ = window.update(cx, |_, window, cx| activate_and_deliver(window, &view, cx));
            }
        });
    })
    .detach();
}

fn activate_and_deliver(window: &mut Window, view: &gpui_kit::Entity<CadenceView>, cx: &mut App) {
    window.activate_window();
    let tags = std::mem::take(&mut cx.global_mut::<MainWindowRegistry>().pending_notifications);
    for tag in tags {
        view.update(cx, |view, cx| {
            view.handle_notification_response(&tag, window, cx);
        });
    }
}

fn persistence_allows_close(cx: &mut App) -> bool {
    let view = cx
        .try_global::<MainWindowRegistry>()
        .and_then(|registry| registry.view.clone());
    view.is_none_or(|view| {
        view.update(cx, |view, _| {
            !matches!(
                view.persistence_state,
                super::state::PersistenceState::Writing
            )
        })
    })
}

/// Handles the main title-bar close control without terminating the tray task.
pub(super) fn close_main_window(window: &mut Window, cx: &mut App) {
    if persistence_allows_close(cx) {
        window.remove_window();
    } else {
        window.push_notification(SAVE_IN_PROGRESS_MESSAGE, cx);
    }
}

/// Handles native window-manager close requests for the main window.
pub(super) fn should_close_main_window(window: &mut Window, cx: &mut App) -> bool {
    let can_close = persistence_allows_close(cx);
    if !can_close {
        window.push_notification(SAVE_IN_PROGRESS_MESSAGE, cx);
    }
    can_close
}

#[cfg(target_os = "linux")]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum TrayCommand {
    Show,
    Quit,
}

#[cfg(target_os = "linux")]
struct CadenceTray {
    sender: async_channel::Sender<TrayCommand>,
}

#[cfg(target_os = "linux")]
impl ksni::Tray for CadenceTray {
    fn id(&self) -> String {
        crate::APPLICATION_ID.to_owned()
    }

    fn title(&self) -> String {
        crate::APPLICATION_NAME.to_owned()
    }

    fn icon_name(&self) -> String {
        crate::APPLICATION_ID.to_owned()
    }

    fn activate(&mut self, _x: i32, _y: i32) {
        let _ = self.sender.try_send(TrayCommand::Show);
    }

    fn menu(&self) -> Vec<ksni::MenuItem<Self>> {
        use ksni::menu::StandardItem;

        vec![
            StandardItem {
                label: "Show Cadence".into(),
                activate: Box::new(|tray: &mut Self| {
                    let _ = tray.sender.try_send(TrayCommand::Show);
                }),
                ..Default::default()
            }
            .into(),
            ksni::MenuItem::Separator,
            StandardItem {
                label: "Quit Cadence".into(),
                activate: Box::new(|tray: &mut Self| {
                    let _ = tray.sender.try_send(TrayCommand::Quit);
                }),
                ..Default::default()
            }
            .into(),
        ]
    }
}

#[cfg(all(target_os = "linux", not(test)))]
fn install_tray(cx: &App) {
    use ksni::TrayMethods as _;

    let (sender, receiver) = async_channel::unbounded();
    let tray = CadenceTray { sender };
    cx.spawn(async move |cx| {
        let Ok(tray_handle) = tray.spawn().await else {
            eprintln!("Cadence could not start the desktop tray service");
            return;
        };

        let shutdown_handle = tray_handle.clone();
        cx.update(|cx| {
            cx.on_app_quit(move |_| {
                let shutdown_handle = shutdown_handle.clone();
                async move {
                    shutdown_handle.shutdown().await;
                }
            })
            .detach();
        });

        while let Ok(command) = receiver.recv().await {
            if !cx.update(|app| dispatch_tray_command(command, app)) {
                break;
            }
        }
    })
    .detach();
}

#[cfg(target_os = "linux")]
fn dispatch_tray_command(command: TrayCommand, cx: &mut App) -> bool {
    match command {
        TrayCommand::Show => {
            present_main_window(None, cx);
            true
        }
        TrayCommand::Quit => {
            if let Some((window, _)) = current_main_window(cx) {
                let _ = window.update(cx, |_, window, _| window.remove_window());
            }
            cx.quit();
            false
        }
    }
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use gpui_kit::TestAppContext;
    use ksni::Tray as _;

    use super::*;

    #[test]
    fn tray_menu_callbacks_enqueue_show_and_quit_commands() {
        let (sender, receiver) = async_channel::unbounded();
        let mut tray = CadenceTray { sender };
        let mut menu = tray.menu();

        let ksni::MenuItem::Standard(show) = menu.remove(0) else {
            panic!("Show menu item should be standard");
        };
        assert_eq!(show.label, "Show Cadence");
        (show.activate)(&mut tray);
        assert_eq!(receiver.try_recv(), Ok(TrayCommand::Show));

        assert!(matches!(menu.remove(0), ksni::MenuItem::Separator));

        let ksni::MenuItem::Standard(quit) = menu.remove(0) else {
            panic!("Quit menu item should be standard");
        };
        assert_eq!(quit.label, "Quit Cadence");
        (quit.activate)(&mut tray);
        assert_eq!(receiver.try_recv(), Ok(TrayCommand::Quit));
    }

    fn open_calendar(cx: &TestAppContext) -> (AnyWindowHandle, gpui_kit::Entity<CadenceView>) {
        cx.update(crate::init);
        cx.update(|app| present_main_window(None, app));
        cx.run_until_parked();
        cx.read(|app| current_main_window(app).unwrap())
    }

    #[gpui_kit::test]
    fn show_dispatch_reuses_the_active_window(cx: &TestAppContext) {
        let (window, _) = open_calendar(cx);
        assert_eq!(cx.read(App::active_window), Some(window));
        assert!(cx.update(|app| dispatch_tray_command(TrayCommand::Show, app)));
        cx.run_until_parked();
        assert_eq!(cx.read(App::active_window), Some(window));
        assert_eq!(cx.read(App::windows), vec![window]);
    }

    #[gpui_kit::test]
    fn tray_and_reminder_restore_one_inactive_calendar(cx: &mut TestAppContext) {
        let (original, calendar) = open_calendar(cx);
        let other = cx.add_empty_window();
        other.update(|window, _| window.activate_window());
        other.run_until_parked();
        assert_ne!(cx.read(App::active_window), Some(original));

        cx.update(|app| {
            assert!(dispatch_tray_command(TrayCommand::Show, app));
            present_main_window(Some("expired-reminder"), app);
            assert!(dispatch_tray_command(TrayCommand::Show, app));
        });
        cx.run_until_parked();
        let (restored, view) = cx.read(|app| current_main_window(app).unwrap());
        assert_ne!(original, restored);
        assert_eq!(cx.read(App::active_window), Some(restored));
        assert_eq!(calendar.entity_id(), view.entity_id());
        assert_eq!(cx.read(App::windows).len(), 2);
        assert!(!cx.read(App::windows).contains(&original));
        assert!(cx.read(|app| {
            app.global::<MainWindowRegistry>()
                .pending_notifications
                .is_empty()
        }));
    }

    #[gpui_kit::test]
    fn restoring_an_open_editor_keeps_the_dialog(cx: &mut TestAppContext) {
        let (original, _) = open_calendar(cx);
        original
            .update(cx, |_, window, cx| {
                window.open_dialog(cx, |dialog, _, _| dialog.title("Draft"))
            })
            .unwrap();
        let other = cx.add_empty_window();
        other.update(|window, _| window.activate_window());
        other.run_until_parked();
        cx.update(|app| present_main_window(None, app));
        cx.run_until_parked();
        assert_eq!(cx.read(App::active_window), Some(original));
        assert!(
            original
                .update(cx, |_, window, app| window.has_active_dialog(app))
                .unwrap()
        );
    }

    #[gpui_kit::test]
    fn tray_reopens_a_closed_calendar_and_quit_stops_dispatch(cx: &mut TestAppContext) {
        let (original, calendar) = open_calendar(cx);
        original
            .update(cx, |_, window, _| window.remove_window())
            .unwrap();
        cx.run_until_parked();
        assert_eq!(cx.read(App::windows).len(), 0);
        assert!(cx.update(|app| dispatch_tray_command(TrayCommand::Show, app)));
        cx.run_until_parked();
        let (restored, view) = cx.read(|app| current_main_window(app).unwrap());
        assert_ne!(restored, original);
        assert_eq!(view.entity_id(), calendar.entity_id());
        assert!(!cx.update(|app| dispatch_tray_command(TrayCommand::Quit, app)));
        cx.run_until_parked();
        assert_eq!(cx.read(App::windows).len(), 0);
    }
}
