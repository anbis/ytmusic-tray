//! Direct AppKit control of the panel window.
//!
//! winit does not redraw a hidden window, so showing the panel from a tray click cannot go through
//! egui viewport commands. The tray handler runs on the main thread and calls these functions.

use std::cell::{Cell, RefCell};

use objc2::MainThreadMarker;
use objc2::rc::Retained;
use objc2_app_kit::{
    NSApplication, NSAutoresizingMaskOptions, NSStatusItem, NSView, NSVisualEffectBlendingMode, NSVisualEffectMaterial,
    NSFloatingWindowLevel, NSNormalWindowLevel, NSVisualEffectState, NSVisualEffectView, NSWindow,
    NSWindowCollectionBehavior, NSWindowOrderingMode, NSWorkspace,
};
use objc2_foundation::NSPoint;
use raw_window_handle::{HasWindowHandle, RawWindowHandle};

const GAP_BELOW_MENU_BAR: f64 = 4.0;
const SCREEN_MARGIN: f64 = 8.0;
const CORNER_RADIUS: f64 = 12.0;

thread_local! {
    static WINDOW: RefCell<Option<Retained<NSWindow>>> = const { RefCell::new(None) };
    static ANCHOR: RefCell<Option<Retained<NSStatusItem>>> = const { RefCell::new(None) };
    static BECAME_KEY: Cell<bool> = const { Cell::new(false) };
    static PINNED: Cell<bool> = const { Cell::new(false) };
}

/// Takes over the eframe window. It stays fully transparent until the first `show`, because eframe
/// makes the window visible after its first frame no matter what the viewport builder says.
pub fn install(handle: &impl HasWindowHandle, anchor: Option<Retained<NSStatusItem>>) -> Result<(), String> {
    MainThreadMarker::new().ok_or("panel::install must run on the main thread")?;
    let raw = handle.window_handle().map_err(|e| e.to_string())?.as_raw();
    let RawWindowHandle::AppKit(appkit) = raw else {
        return Err("not an AppKit window".into());
    };
    // SAFETY: winit hands out a valid NSView pointer for the lifetime of the window.
    let view: &NSView = unsafe { appkit.ns_view.cast().as_ref() };
    let window = view.window().ok_or("view has no window")?;
    window.setAlphaValue(0.0);
    window.setCollectionBehavior(NSWindowCollectionBehavior::MoveToActiveSpace);
    WINDOW.with(|w| *w.borrow_mut() = Some(window));
    ANCHOR.with(|a| *a.borrow_mut() = anchor);
    Ok(())
}

/// Puts a blurred, translucent material behind the egui drawing (design D9) and rounds the panel's
/// corners. Returns false when it could not, and the panel then paints a solid background.
/// Whether the owner asked macOS for less transparency or more contrast; the panel then keeps a
/// solid background, read once at start.
pub fn prefers_solid_background() -> bool {
    let workspace = NSWorkspace::sharedWorkspace();
    workspace.accessibilityDisplayShouldReduceTransparency() || workspace.accessibilityDisplayShouldIncreaseContrast()
}

/// Whether the owner turned on "Reduce motion": then nothing in the panel or the icon moves.
pub fn prefers_reduced_motion() -> bool {
    NSWorkspace::sharedWorkspace().accessibilityDisplayShouldReduceMotion()
}

pub fn install_blur() -> bool {
    if std::env::var_os("YTMUSIC_NO_BLUR").is_some() {
        return false;
    }
    let mut installed = false;
    with_window(|window, mtm| {
        let Some(content) = window.contentView() else { return };
        // wgpu draws into the content view's own layer, and anything inside that view is drawn
        // over it. So the material goes next to the content view, under it, in the window's frame
        // view; winit's view itself is left where it is.
        let Some(frame_view) = (unsafe { content.superview() }) else { return };
        let effect = NSVisualEffectView::initWithFrame(mtm.alloc(), content.frame());
        effect.setMaterial(NSVisualEffectMaterial::HUDWindow);
        effect.setBlendingMode(NSVisualEffectBlendingMode::BehindWindow);
        effect.setState(NSVisualEffectState::Active);
        effect.setAutoresizingMask(NSAutoresizingMaskOptions::ViewWidthSizable | NSAutoresizingMaskOptions::ViewHeightSizable);
        frame_view.addSubview_positioned_relativeTo(&effect, NSWindowOrderingMode::Below, Some(&content));
        round_corners(&content);
        round_corners(&effect);
        window.setOpaque(false);
        window.setHasShadow(true);
        installed = true;
    });
    installed
}

fn round_corners(view: &NSView) {
    view.setWantsLayer(true);
    // SAFETY: a layer-backed view has a CALayer; these are plain property setters on it.
    unsafe {
        let layer: *mut objc2::runtime::AnyObject = objc2::msg_send![view, layer];
        if !layer.is_null() {
            let _: () = objc2::msg_send![layer, setCornerRadius: CORNER_RADIUS];
            let _: () = objc2::msg_send![layer, setMasksToBounds: true];
        }
    }
}

fn with_window(f: impl FnOnce(&NSWindow, MainThreadMarker)) {
    let Some(mtm) = MainThreadMarker::new() else { return };
    WINDOW.with(|w| {
        if let Some(window) = w.borrow().as_ref() {
            f(window, mtm);
        }
    });
}

pub fn is_shown() -> bool {
    let mut shown = false;
    with_window(|w, _| shown = w.isVisible() && w.alphaValue() > 0.0);
    shown
}

pub fn show() {
    with_window(|window, mtm| {
        position_under_anchor(window, mtm);
        window.setAlphaValue(1.0);
        BECAME_KEY.with(|k| k.set(false));
        NSApplication::sharedApplication(mtm).activate();
        window.makeKeyAndOrderFront(None);
    });
}

pub fn hide() {
    with_window(|window, _| {
        window.orderOut(None);
        window.setAlphaValue(1.0);
    });
}

pub fn toggle() {
    if is_shown() { hide() } else { show() }
}

/// While pinned the panel floats above other apps and stays open when it loses focus, so the owner
/// can drag from it into System Settings.
pub fn set_pinned(pinned: bool) {
    if PINNED.with(|p| p.replace(pinned)) == pinned {
        return;
    }
    with_window(|window, _| window.setLevel(if pinned { NSFloatingWindowLevel } else { NSNormalWindowLevel }));
}

/// Starts dragging `bundle` out of the panel as a file.
pub fn drag_file(bundle: &std::path::Path) -> Result<(), String> {
    let mut result = Err("no panel window".to_string());
    with_window(|window, _| result = super::drag::start(window, bundle));
    result
}

/// Called every frame: hides the panel once it has been focused and then lost focus.
pub fn hide_if_focus_lost() {
    if PINNED.with(|p| p.get()) {
        return;
    }
    let mut lost = false;
    with_window(|window, _| {
        if !window.isVisible() || window.alphaValue() == 0.0 {
            return;
        }
        if window.isKeyWindow() {
            BECAME_KEY.with(|k| k.set(true));
        } else if BECAME_KEY.with(|k| k.get()) {
            lost = true;
        }
    });
    if lost {
        hide();
    }
}

/// Puts the panel's top edge just under the status item, centred on it, kept on screen.
fn position_under_anchor(window: &NSWindow, mtm: MainThreadMarker) {
    let anchor_frame = ANCHOR.with(|a| {
        a.borrow()
            .as_ref()
            .and_then(|item| item.button(mtm))
            .and_then(|button| button.window())
            .map(|w| (w.frame(), w.screen()))
    });
    let Some((icon, screen)) = anchor_frame else { return };
    let panel = window.frame();
    let mut x = icon.origin.x + icon.size.width / 2.0 - panel.size.width / 2.0;
    if let Some(screen) = screen {
        let visible = screen.visibleFrame();
        let max_x = visible.origin.x + visible.size.width - panel.size.width - SCREEN_MARGIN;
        x = x.min(max_x).max(visible.origin.x + SCREEN_MARGIN);
    }
    window.setFrameTopLeftPoint(NSPoint::new(x, icon.origin.y - GAP_BELOW_MENU_BAR));
}
