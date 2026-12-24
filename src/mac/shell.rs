//! The item in the menu bar and its menu.

use super::util::{autostart, library};
use crate::app::{self, dispatch, App, Command, Event, Timer, Widget};
use crate::worker::{self, Job};
use block2::RcBlock;
use nbacore::brand;
use nbacore::game::Team;
use nbacore::settings::Settings;
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, NSObject, ProtocolObject};
use objc2::{define_class, msg_send, sel, MainThreadMarker, MainThreadOnly};
use objc2_app_kit::*;
use objc2_foundation::*;
use std::ptr::NonNull;
use std::sync::mpsc::Sender;

/// Nothing here needs events of its own.
pub enum ShellEvent {}

/// Hands events from the worker's thread to the main one.
#[derive(Clone, Copy)]
pub struct Poster;

impl Poster {
    pub fn post(self, event: Event) {
        dispatch2::DispatchQueue::main().exec_async(move || dispatch(event));
    }
}

define_class!(
    // SAFETY: NSObject may be subclassed, and nothing is stored here.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "NbaWidgetTarget"]
    struct Target;

    impl Target {
        #[unsafe(method(clicked:))]
        fn clicked(&self, button: &NSStatusBarButton) {
            let event = NSApplication::sharedApplication(self.mtm()).currentEvent();
            let right = event.is_some_and(|event| {
                event.r#type() == NSEventType::RightMouseUp || event.modifierFlags().contains(NSEventModifierFlags::Control)
            });
            if right { self.show_menu(button) } else { dispatch(Event::Command(Command::Games)) }
        }

        #[unsafe(method(chosen:))]
        fn chosen(&self, item: &NSMenuItem) {
            let command = COMMANDS.iter().find(|(command, _)| *command as isize == item.tag());
            if let Some((command, _)) = command {
                dispatch(Event::Command(*command));
            }
        }
    }
);

const COMMANDS: [(Command, &str); 4] = [
    (Command::Games, "Tất cả các trận"),
    (Command::Refresh, "Làm mới"),
    (Command::Settings, "Cài đặt…"),
    (Command::Exit, "Thoát"),
];

impl Target {
    fn show_menu(&self, button: &NSStatusBarButton) {
        let menu = NSMenu::new(self.mtm());
        for (command, text) in COMMANDS {
            if matches!(command, Command::Settings | Command::Exit) {
                menu.addItem(&NSMenuItem::separatorItem(self.mtm()));
            }
            // SAFETY: the method exists above and takes the item.
            unsafe {
                let item = menu.addItemWithTitle_action_keyEquivalent(&NSString::from_str(text), Some(sel!(chosen:)), ns_string!(""));
                item.setTarget(Some(self));
                item.setTag(command as isize);
            }
        }
        let below = NSPoint::new(0.0, button.bounds().size.height + 5.0);
        menu.popUpMenuPositioningItem_atLocation_inView(None, below, Some(button));
    }
}

pub struct Shell {
    item: Retained<NSStatusItem>,
    target: Retained<Target>,
    timers: [Option<Retained<NSTimer>>; 2],
    /// What the item shows, to change it only when needed.
    shown: Option<(Vec<(String, bool)>, bool)>,
    mtm: MainThreadMarker,
}

pub fn run() {
    let mtm = MainThreadMarker::new().expect("main thread");
    let program = NSApplication::sharedApplication(mtm);
    program.setActivationPolicy(NSApplicationActivationPolicy::Accessory); // no icon in the Dock

    // Otherwise the Mac slows down programs without a window, and the scores come late.
    let _awake = NSProcessInfo::processInfo().beginActivityWithOptions_reason(
        NSActivityOptions::UserInitiatedAllowingIdleSystemSleep, ns_string!("Live scores"));

    let folder = library("Application Support").join(brand::ID);
    let settings_path = folder.join("settings.json");
    let settings = Settings::load(&settings_path);
    autostart::refresh_path();
    // SAFETY: a plain initializer.
    let target: Retained<Target> = unsafe { msg_send![Target::alloc(mtm), init] };
    let shell = Shell {
        item: NSStatusBar::systemStatusBar().statusItemWithLength(NSVariableStatusItemLength),
        target, timers: [None, None], shown: None, mtm,
    };
    if let Some(button) = shell.item.button(mtm) {
        // SAFETY: the method exists above and takes the button.
        unsafe {
            button.setTarget(Some(&shell.target));
            button.setAction(Some(sel!(clicked:)));
        }
        button.sendActionOn(NSEventMask::LeftMouseUp | NSEventMask::RightMouseUp);
    }
    // The user can drag it to another place, which the Mac then remembers.
    shell.item.setAutosaveName(Some(&NSString::from_str(brand::ID)));

    let woke = RcBlock::new(|_: NonNull<NSNotification>| dispatch(Event::Resumed));
    // SAFETY: the block takes what this method hands out. It is meant to stay for good.
    let _observer: Retained<ProtocolObject<dyn NSObjectProtocol>> = unsafe {
        NSWorkspace::sharedWorkspace().notificationCenter()
            .addObserverForName_object_queue_usingBlock(Some(NSWorkspaceDidWakeNotification), None, None, &woke)
    };

    let jobs = worker::start(Poster);
    app::set(Some(App::new(shell, settings, settings_path, library("Caches").join(brand::ID).join("logos"), jobs)));
    dispatch(Event::Command(Command::Refresh));
    program.run();
}

impl Shell {
    fn button_window(&self) -> Option<Retained<NSWindow>> {
        self.item.button(self.mtm)?.window()
    }

    /// Pixels per point of the screen with the item.
    pub fn scale(&self) -> f32 {
        // Lets tests draw as on a Retina screen; not part of the released program.
        #[cfg(debug_assertions)]
        if let Some(scale) = std::env::var("NBAWIDGET_SCALE").ok().and_then(|scale| scale.parse().ok()) {
            return scale;
        }
        self.button_window().map_or(2.0, |window| window.backingScaleFactor() as f32)
    }

    /// Where the item is, and the part of its screen below the menu bar.
    pub fn anchor(&self) -> (NSRect, NSRect) {
        let window = self.button_window();
        let screen = window.as_ref().and_then(|w| w.screen()).or_else(|| NSScreen::mainScreen(self.mtm));
        let free = screen.map_or(NSRect::ZERO, |screen| screen.visibleFrame());
        (window.map_or(free, |window| window.frame()), free)
    }

    pub fn start_timer(&mut self, timer: Timer) {
        self.stop_timer(timer);
        let fire = RcBlock::new(move |_: NonNull<NSTimer>| dispatch(Event::Timer(timer)));
        // SAFETY: made and run on the main thread, so the block need not be sendable.
        let scheduled = unsafe {
            let scheduled = NSTimer::timerWithTimeInterval_repeats_block(timer.milliseconds() as f64 / 1000.0, true, &fire);
            // Also while a menu is open.
            NSRunLoop::mainRunLoop().addTimer_forMode(&scheduled, NSRunLoopCommonModes);
            scheduled
        };
        self.timers[timer as usize] = Some(scheduled);
    }

    pub fn stop_timer(&mut self, timer: Timer) {
        if let Some(timer) = self.timers[timer as usize].take() {
            timer.invalidate();
        }
    }

    pub fn set_tip(&mut self, tip: &str) {
        if let Some(button) = self.item.button(self.mtm) {
            button.setToolTip(Some(&NSString::from_str(tip)));
        }
    }

    pub fn quit(&self) {
        NSApplication::sharedApplication(self.mtm).terminate(None);
    }

    /// The platform's own choice on the settings page.
    pub fn switched(settings: &Settings) -> bool {
        settings.compact
    }

    pub fn switch(settings: &mut Settings) {
        settings.compact = !settings.compact;
    }

    pub fn handle(&mut self, event: ShellEvent, _: &Sender<Job>) -> bool {
        match event {}
    }

    /// Shows the game as text, which the Mac colors to suit the menu bar.
    pub fn place(&mut self, widget: Widget, _: &Sender<Job>) {
        let pieces = match widget.game {
            None => vec![(widget.message.to_string(), false)],
            Some(game) => {
                let side = |team: &Team, name_first: bool| match team.score {
                    Some(score) if name_first => format!("{} {score}", team.abbreviation),
                    Some(score) => format!("{score} {}", team.abbreviation),
                    None => team.abbreviation.clone(),
                };
                let mut pieces = vec![
                    (side(&game.away, true), game.away_leads()),
                    (if game.has_score() { " – " } else { " @ " }.to_string(), false),
                    (side(&game.home, false), game.home_leads()),
                ];
                if !widget.settings.compact {
                    let status = game.display_status(super::util::to_local(game.start), super::util::now().0);
                    pieces.push((format!("  {status}"), false));
                }
                pieces
            }
        };
        let look = (pieces, widget.stale);
        if self.shown.as_ref() == Some(&look) {
            return;
        }
        let Some(button) = self.item.button(self.mtm) else { return };
        let title = NSMutableAttributedString::new();
        for (text, strong) in &look.0 {
            // SAFETY: extern constants of AppKit, and a font for the font's name.
            unsafe {
                let weight = if *strong { NSFontWeightSemibold } else { NSFontWeightRegular };
                let font = NSFont::monospacedDigitSystemFontOfSize_weight(13.0, weight);
                let value: &AnyObject = font.as_ref();
                let attributes = NSDictionary::from_slices(&[NSFontAttributeName], &[value]);
                title.appendAttributedString(&NSAttributedString::new_with_attributes(&NSString::from_str(text), &attributes));
            }
        }
        button.setAttributedTitle(&title);
        button.setAppearsDisabled(look.1); // gray while the numbers may be out of date
        self.shown = Some(look);
    }
}

