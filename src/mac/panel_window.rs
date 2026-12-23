//! The window of the panel. What is in it comes from `panel`.

use super::gfx::{Canvas, RectF};
use super::shell::Shell;
use crate::app::{dispatch, Event, Key};
use crate::panel::WINDOW_RADIUS;
use objc2::rc::Retained;
use objc2::runtime::{AnyClass, AnyObject};
use objc2::{define_class, msg_send, AnyThread, MainThreadMarker, MainThreadOnly};
use objc2_app_kit::*;
use objc2_foundation::*;
use objc2_quartz_core::{CALayer, CATransaction};

/// Distance to the menu bar and the screen's edges.
const GAP: f64 = 8.0;
/// Room beside and below the glass for the shadow it draws itself. Above it there is only the gap.
const SHADOW: f64 = 32.0;
/// Drawn over the glass, so that the text can be read whatever is behind it.
const SHADE: u32 = 0x660A_0A0A;

define_class!(
    // SAFETY: NSPanel may be subclassed, and nothing is stored here.
    #[unsafe(super(NSPanel))]
    #[thread_kind = MainThreadOnly]
    #[name = "NbaWidgetPanel"]
    struct Window;

    impl Window {
        // Windows without a frame normally get no keys.
        #[unsafe(method(canBecomeKeyWindow))]
        fn can_become_key(&self) -> bool {
            true
        }

        // Only clicks beside the glass, on its shadow, get here.
        #[unsafe(method(mouseDown:))]
        fn mouse_down(&self, _: &NSEvent) {
            dispatch(Event::ClickAway(id(self)));
        }

        #[unsafe(method(resignKeyWindow))]
        fn resign_key(&self) {
            let _: () = unsafe { msg_send![super(self), resignKeyWindow] };
            dispatch(Event::ClickAway(id(self)));
        }
    }
);

define_class!(
    // SAFETY: NSView may be subclassed, and nothing is stored here.
    #[unsafe(super(NSView))]
    #[thread_kind = MainThreadOnly]
    #[name = "NbaWidgetView"]
    struct View;

    impl View {
        #[unsafe(method(isFlipped))]
        fn is_flipped(&self) -> bool {
            true
        }

        #[unsafe(method(acceptsFirstResponder))]
        fn accepts_first_responder(&self) -> bool {
            true
        }

        #[unsafe(method(acceptsFirstMouse:))]
        fn accepts_first_mouse(&self, _: Option<&NSEvent>) -> bool {
            true
        }

        // Otherwise the window would take it for a click beside the glass.
        #[unsafe(method(mouseDown:))]
        fn mouse_down(&self, _: &NSEvent) {}

        #[unsafe(method(mouseUp:))]
        fn mouse_up(&self, event: &NSEvent) {
            let (x, y) = self.position(event);
            dispatch(Event::Click(x, y));
        }

        #[unsafe(method(mouseMoved:))]
        fn mouse_moved(&self, event: &NSEvent) {
            dispatch(Event::Pointer(Some(self.position(event))));
        }

        #[unsafe(method(mouseEntered:))]
        fn mouse_entered(&self, event: &NSEvent) {
            dispatch(Event::Pointer(Some(self.position(event))));
        }

        #[unsafe(method(mouseExited:))]
        fn mouse_exited(&self, _: &NSEvent) {
            dispatch(Event::Pointer(None));
        }

        #[unsafe(method(scrollWheel:))]
        fn scroll_wheel(&self, event: &NSEvent) {
            // A trackpad reports points, a wheel lines.
            let distance = |event: &NSEvent| -event.scrollingDeltaY() * if event.hasPreciseScrollingDeltas() { 1.0 } else { 20.0 };
            let mut amount = distance(event);
            // A trackpad can be faster than drawing; what is already waiting is drawn together, so that the page never lags.
            let program = NSApplication::sharedApplication(self.mtm());
            // SAFETY: an extern constant of Foundation.
            let mode = unsafe { NSDefaultRunLoopMode };
            while let Some(next) = program.nextEventMatchingMask_untilDate_inMode_dequeue(NSEventMask::ScrollWheel, None, mode, true) {
                amount += distance(&next);
            }
            if amount != 0.0 {
                dispatch(Event::Scroll(amount as f32));
            }
        }

        // The Mac keeps Ctrl+Tab for itself unless it is taken here.
        #[unsafe(method(performKeyEquivalent:))]
        fn perform_key_equivalent(&self, event: &NSEvent) -> bool {
            let taken = event.keyCode() == 48 && event.modifierFlags().contains(NSEventModifierFlags::Control);
            if taken {
                self.press(event);
            }
            taken
        }

        #[unsafe(method(keyDown:))]
        fn key_down(&self, event: &NSEvent) {
            self.press(event);
        }
    }
);

impl View {
    fn press(&self, event: &NSEvent) {
        let key = match event.keyCode() {
            53 => Key::Escape,
            36 | 76 | 49 => Key::Enter, // also the space bar
            35 => Key::P,
            48 => Key::Tab,
            123 => Key::Left,
            124 => Key::Right,
            125 => Key::Down,
            126 => Key::Up,
            _ => return,
        };
        let flags = event.modifierFlags();
        dispatch(Event::Key {
            key,
            shift: flags.contains(NSEventModifierFlags::Shift),
            control: flags.contains(NSEventModifierFlags::Control),
        });
    }

    /// In pixels, from the top left corner.
    fn position(&self, event: &NSEvent) -> (i32, i32) {
        let at = self.convertPoint_fromView(event.locationInWindow(), None);
        let scale = self.layer().map_or(1.0, |layer| layer.contentsScale());
        ((at.x * scale) as i32, (at.y * scale) as i32)
    }
}

fn id(window: &Window) -> isize {
    window as *const Window as isize
}

pub struct PanelWindow {
    window: Retained<Window>,
    view: Retained<View>,
    layer: Retained<CALayer>,
    glass: Option<Retained<NSGlassEffectView>>,
    /// Closes the panel on a click in another program, also one that does not take the focus.
    monitor: Option<Retained<AnyObject>>,
    /// The item in the menu bar, on the screen, and the part of that screen that is free.
    anchor: NSRect,
    screen: NSRect,
    scale: f32,
}

impl PanelWindow {
    pub fn open(shell: &Shell) -> PanelWindow {
        let mtm = MainThreadMarker::new().expect("main thread");
        let nothing = NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(1.0, 1.0));
        let style = NSWindowStyleMask::Borderless | NSWindowStyleMask::NonactivatingPanel;
        // SAFETY: the designated initializer, with values of the right types.
        let window: Retained<Window> = unsafe {
            msg_send![Window::alloc(mtm), initWithContentRect: nothing, styleMask: style,
                backing: NSBackingStoreType::Buffered, defer: false]
        };
        let view: Retained<View> = unsafe { msg_send![View::alloc(mtm), initWithFrame: nothing] };
        // SAFETY: we keep the window ourselves, so closing must not free it.
        unsafe { window.setReleasedWhenClosed(false) };
        window.setOpaque(false);
        window.setBackgroundColor(Some(&NSColor::clearColor()));
        window.setHasShadow(true);
        window.setLevel(NSPopUpMenuWindowLevel);
        window.setHidesOnDeactivate(false);
        window.setCollectionBehavior(NSWindowCollectionBehavior::CanJoinAllSpaces | NSWindowCollectionBehavior::FullScreenAuxiliary);

        let layer = CALayer::new();
        layer.setContentsScale(shell.scale() as f64);
        view.setLayer(Some(&layer));
        view.setWantsLayer(true);
        let options = NSTrackingAreaOptions::MouseMoved | NSTrackingAreaOptions::MouseEnteredAndExited
            | NSTrackingAreaOptions::ActiveAlways | NSTrackingAreaOptions::InVisibleRect;
        // SAFETY: the view handles the events of its own tracking area.
        let area = unsafe {
            NSTrackingArea::initWithRect_options_owner_userInfo(NSTrackingArea::alloc(), nothing, options, Some(&view), None)
        };
        view.addTrackingArea(&area);
        // Macs before version 26 have no glass, and some people turn see-through things off.
        let see_through = !NSWorkspace::sharedWorkspace().accessibilityDisplayShouldReduceTransparency();
        let glass = (see_through && AnyClass::get(c"NSGlassEffectView").is_some()).then(|| {
            let glass = NSGlassEffectView::new(mtm);
            glass.setCornerRadius(WINDOW_RADIUS as f64);
            // The text is white, so the glass stays dark also over bright windows.
            // SAFETY: an extern constant of AppKit.
            glass.setAppearance(NSAppearance::appearanceNamed(unsafe { NSAppearanceNameDarkAqua }).as_deref());
            view.setAutoresizingMask(NSAutoresizingMaskOptions::ViewWidthSizable | NSAutoresizingMaskOptions::ViewHeightSizable);
            glass.setContentView(Some(&view));
            let around = NSView::new(mtm);
            around.addSubview(&glass);
            window.setContentView(Some(&around));
            window.setHasShadow(false); // it would have square corners
            glass
        });
        if glass.is_none() {
            window.setContentView(Some(&view));
        }
        window.makeFirstResponder(Some(&view));

        let this = id(&window);
        let clicked = block2::RcBlock::new(move |_: std::ptr::NonNull<NSEvent>| dispatch(Event::ClickAway(this)));
        let clicks = NSEventMask::LeftMouseDown | NSEventMask::RightMouseDown;
        let monitor = NSEvent::addGlobalMonitorForEventsMatchingMask_handler(clicks, &clicked);
        let (anchor, screen) = shell.anchor();
        PanelWindow { window, view, layer, glass, monitor, anchor, screen, scale: shell.scale() }
    }

    pub fn id(&self) -> isize {
        id(&self.window)
    }

    pub fn show(&self) {
        self.window.makeKeyAndOrderFront(None);
    }

    pub fn close(self) {
        if let Some(monitor) = &self.monitor {
            // SAFETY: it came from adding a monitor.
            unsafe { NSEvent::removeMonitor(monitor) };
        }
        self.window.close();
    }

    /// What to draw over the glass, if there is any.
    pub fn glass(&self) -> Option<u32> {
        self.glass.as_ref().map(|_| SHADE)
    }

    /// The greatest possible height, at 100% scale.
    pub fn room(&self) -> f32 {
        (self.screen.size.height - 2.0 * GAP) as f32
    }

    /// Where the mouse is on the screen.
    pub fn mouse() -> (i32, i32) {
        let at = NSEvent::mouseLocation();
        (at.x as i32, at.y as i32)
    }

    pub fn set_title(&self, title: &str) {
        let title = NSString::from_str(title);
        self.window.setTitle(&title);
        self.view.setAccessibilityLabel(Some(&title));
    }

    pub fn present(&self, canvas: &Canvas) {
        let (width, height) = (canvas.width as f64 / self.scale as f64, canvas.height as f64 / self.scale as f64);
        // Below the middle of the item, as far as the screen allows. Here y grows upwards.
        let (left, right) = (self.screen.origin.x + GAP, self.screen.origin.x + self.screen.size.width - GAP - width);
        let x = (self.anchor.origin.x + (self.anchor.size.width - width) / 2.0).min(right).max(left);
        let top = self.screen.origin.y + self.screen.size.height - GAP;
        let mut frame = NSRect::new(NSPoint::new(x.round(), top - height), NSSize::new(width, height));
        if let Some(glass) = &self.glass {
            let inside = NSRect::new(NSPoint::new(SHADOW, SHADOW), frame.size);
            if glass.frame() != inside {
                glass.setFrame(inside);
            }
            frame.origin.x -= SHADOW;
            frame.origin.y -= SHADOW;
            frame.size.width += 2.0 * SHADOW;
            frame.size.height += SHADOW + GAP;
        }
        let resized = self.window.frame() != frame;
        if resized {
            self.window.setFrame_display(frame, false);
        }
        if let Some(content) = canvas.content() {
            // Otherwise the Mac blends each picture into the next, which blurs everything while scrolling.
            CATransaction::begin();
            CATransaction::setDisableActions(true);
            // SAFETY: a picture is one of the contents a layer takes.
            unsafe { self.layer.setContents(Some(content.as_ref())) };
            CATransaction::commit();
        }
        if resized {
            self.window.invalidateShadow(); // follows the round corners
        }
    }

    /// Shows a text when the mouse rests in an area.
    pub fn set_tooltip(&self, tip: Option<(&RectF, &str)>) {
        self.view.setToolTip(tip.map(|(_, text)| NSString::from_str(text)).as_deref());
    }
}
