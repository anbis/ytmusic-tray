//! Drags this app's bundle out of the panel as a file, so the owner drops it straight into the Full
//! Disk Access list: macOS lets no app grant that access itself, nor ask for it with a prompt.

use std::cell::RefCell;
use std::path::Path;

use objc2::rc::Retained;
use objc2::runtime::{NSObject, NSObjectProtocol, ProtocolObject};
use objc2::{define_class, msg_send, AllocAnyThread, MainThreadMarker, MainThreadOnly, Message};
use objc2_app_kit::{
    NSApplication, NSDragOperation, NSDraggingContext, NSDraggingItem, NSDraggingSession, NSDraggingSource, NSEvent,
    NSEventModifierFlags, NSEventType, NSWindow, NSWorkspace,
};
use objc2_foundation::{NSArray, NSPoint, NSProcessInfo, NSRect, NSSize, NSString, NSURL};

const ICON_SIZE: f64 = 64.0;

thread_local! {
    // AppKit does not promise to retain the source for the whole session; the window gets the
    // button release when it ends.
    static SESSION: RefCell<Option<(Retained<DragSource>, Retained<NSWindow>)>> = const { RefCell::new(None) };
}

define_class!(
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "YTMusicTrayDragSource"]
    struct DragSource;

    unsafe impl NSObjectProtocol for DragSource {}

    unsafe impl NSDraggingSource for DragSource {
        #[unsafe(method(draggingSession:sourceOperationMaskForDraggingContext:))]
        fn operation_mask(&self, _session: &NSDraggingSession, context: NSDraggingContext) -> NSDragOperation {
            if context == NSDraggingContext::OutsideApplication { NSDragOperation::Copy } else { NSDragOperation::None }
        }

        #[unsafe(method(draggingSession:endedAtPoint:operation:))]
        fn ended(&self, _session: &NSDraggingSession, _point: NSPoint, _operation: NSDragOperation) {
            release_mouse();
        }
    }
);

impl DragSource {
    fn new(mtm: MainThreadMarker) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(());
        unsafe { msg_send![super(this), init] }
    }
}

/// Starts dragging `bundle` from under the mouse in `window`; call it when egui reports the drag
/// start, while the mouse button is still down.
pub fn start(window: &NSWindow, bundle: &Path) -> Result<(), String> {
    let mtm = MainThreadMarker::new().ok_or("drag must start on the main thread")?;
    let view = window.contentView().ok_or("window has no view")?;
    let path = NSString::from_str(bundle.to_str().ok_or("bundle path is not UTF-8")?);
    let url = NSURL::fileURLWithPath(&path);

    let item = NSDraggingItem::initWithPasteboardWriter(NSDraggingItem::alloc(), ProtocolObject::from_ref(&*url));
    let icon = NSWorkspace::sharedWorkspace().iconForFile(&path);
    let at = view.convertPoint_fromView(window.mouseLocationOutsideOfEventStream(), None);
    let frame = NSRect::new(
        NSPoint::new(at.x - ICON_SIZE / 2.0, at.y - ICON_SIZE / 2.0),
        NSSize::new(ICON_SIZE, ICON_SIZE),
    );
    // SAFETY: an NSImage is a valid contents object for a dragging frame.
    unsafe { item.setDraggingFrame_contents(frame, Some(&icon)) };

    let event = mouse_event(window, NSEventType::LeftMouseDragged).ok_or("could not make a mouse event")?;
    let source = DragSource::new(mtm);
    view.beginDraggingSessionWithItems_event_source(
        &NSArray::from_retained_slice(&[item]),
        &event,
        ProtocolObject::from_ref(&*source),
    );
    SESSION.with(|s| *s.borrow_mut() = Some((source, window.retain())));
    Ok(())
}

/// The drag session swallows the button release, so winit (and egui) would think the button is
/// still down; post the release ourselves.
fn release_mouse() {
    let Some(mtm) = MainThreadMarker::new() else { return };
    let Some((_, window)) = SESSION.with(|s| s.borrow_mut().take()) else { return };
    if let Some(event) = mouse_event(&window, NSEventType::LeftMouseUp) {
        NSApplication::sharedApplication(mtm).postEvent_atStart(&event, false);
    }
}

fn mouse_event(window: &NSWindow, kind: NSEventType) -> Option<Retained<NSEvent>> {
    NSEvent::mouseEventWithType_location_modifierFlags_timestamp_windowNumber_context_eventNumber_clickCount_pressure(
        kind,
        window.mouseLocationOutsideOfEventStream(),
        NSEventModifierFlags::empty(),
        NSProcessInfo::processInfo().systemUptime(),
        window.windowNumber(),
        None,
        0,
        1,
        1.0,
    )
}
