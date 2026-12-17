//! The app's presence on macOS: menu bar icon, its menu, the panel window and tool checks.

mod drag;
pub mod panel;
pub mod tools;

use tray_icon::menu::{Menu, MenuEvent, MenuId, MenuItem};
use tray_icon::{Icon, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};

use crate::core::Command;

pub struct Tray {
    icon: TrayIcon,
}

impl Tray {
    /// Must be called once the event loop runs (from the eframe app creator).
    pub fn create(
        ctx: egui::Context,
        commands: tokio::sync::mpsc::UnboundedSender<Command>,
    ) -> Result<Self, String> {
        let play_pause = MenuItem::new("Відтворити/Пауза", true, None);
        let quit = MenuItem::new("Вийти", true, None);
        let menu = Menu::new();
        menu.append_items(&[&play_pause, &quit]).map_err(|e| e.to_string())?;

        let icon = TrayIconBuilder::new()
            .with_icon_templated(menu_bar_icon())
            .with_tooltip(crate::APP_NAME)
            .with_menu(Box::new(menu))
            .with_menu_on_left_click(false)
            .build()
            .map_err(|e| e.to_string())?;

        let click_ctx = ctx.clone();
        TrayIconEvent::set_event_handler(Some(move |event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                panel::toggle();
                click_ctx.request_repaint();
            }
        }));

        let ids = MenuIds { play_pause: play_pause.id().clone(), quit: quit.id().clone() };
        MenuEvent::set_event_handler(Some(std::sync::Arc::new(move |event: MenuEvent| {
            if event.id == ids.quit {
                self::quit();
            } else if event.id == ids.play_pause {
                let _ = commands.send(Command::TogglePlayPause);
                ctx.request_repaint();
            }
        })));

        Ok(Self { icon })
    }

    pub fn status_item(&self) -> Option<objc2::rc::Retained<objc2_app_kit::NSStatusItem>> {
        self.icon.ns_status_item()
    }
}

struct MenuIds {
    play_pause: MenuId,
    quit: MenuId,
}

/// A 36×36 (18 pt @2x) template image: a ring with a play triangle. Only alpha matters for a
/// template image; macOS tints it for light and dark menu bars.
fn menu_bar_icon() -> Icon {
    const SIZE: u32 = 36;
    let mut rgba = vec![0u8; (SIZE * SIZE * 4) as usize];
    let c = (SIZE as f32 - 1.0) / 2.0;
    for y in 0..SIZE {
        for x in 0..SIZE {
            let (fx, fy) = (x as f32 - c, y as f32 - c);
            let r = (fx * fx + fy * fy).sqrt();
            let ring = (13.0..=16.5).contains(&r);
            // Triangle pointing right: x from -5 to 7, half-height shrinking towards the tip.
            let tri = (-5.0..=7.0).contains(&fx) && fy.abs() <= (7.0 - fx) * 0.58;
            if ring || tri {
                let i = ((y * SIZE + x) * 4) as usize;
                rgba[i + 3] = 255;
            }
        }
    }
    Icon::from_rgba(rgba, SIZE, SIZE).expect("valid icon")
}

/// Stops yt-dlp runs and deletes cookie files before exiting: `exit` itself runs no destructors.
pub fn quit() -> ! {
    crate::extract::stop_all();
    crate::session::remove_cookie_files();
    std::process::exit(0);
}
