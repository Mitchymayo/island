//! The app on its own: the workers, and a menu bar item to pause them.

use objc2::rc::Retained;
use objc2::runtime::{AnyClass, AnyObject, Bool};
use objc2::{define_class, msg_send, sel, MainThreadMarker, MainThreadOnly};
use objc2_app_kit::*;
use objc2_foundation::*;

#[link(name = "ServiceManagement", kind = "framework")]
extern "C" {}

/// Open at login, through SMAppService. Returns whether it is on afterwards.
fn login(change: bool) -> bool {
    unsafe {
        let Some(class) = AnyClass::get(c"SMAppService") else { return false };
        let service: Retained<AnyObject> = msg_send![class, mainAppService];
        let on = |s: &AnyObject| -> bool {
            let status: isize = msg_send![s, status];
            status == 1
        };
        if change {
            let none = std::ptr::null_mut::<*mut AnyObject>();
            let _: Bool = if on(&service) { msg_send![&*service, unregisterAndReturnError: none] } else { msg_send![&*service, registerAndReturnError: none] };
        }
        on(&service)
    }
}

fn tick(item: &NSMenuItem, on: bool) {
    item.setState(if on { NSControlStateValueOn } else { NSControlStateValueOff });
}

define_class!(
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "BoardwalkMenu"]
    struct Menu;

    impl Menu {
        #[unsafe(method(pause:))]
        fn pause(&self, item: &NSMenuItem) {
            let paused = item.state() != NSControlStateValueOn;
            tick(item, paused);
            boardwalk::set(!paused);
        }

        #[unsafe(method(login:))]
        fn login(&self, item: &NSMenuItem) {
            tick(item, login(true));
        }
    }
);

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if let [_, flag, folder] = args.as_slice() {
        if flag == "--pictures" {
            return boardwalk::pictures(folder);
        }
    }
    let mtm = MainThreadMarker::new().expect("main thread");
    let app = NSApplication::sharedApplication(mtm);
    app.setActivationPolicy(NSApplicationActivationPolicy::Accessory);

    let menu = NSMenu::new(mtm);
    let target: Retained<Menu> = unsafe { msg_send![Menu::alloc(mtm), init] };
    let add = |title: &str, action, key: &str| {
        let item = unsafe { NSMenuItem::initWithTitle_action_keyEquivalent(NSMenuItem::alloc(mtm), &NSString::from_str(title), Some(action), &NSString::from_str(key)) };
        menu.addItem(&item);
        item
    };
    let pause = add("Pause", sel!(pause:), "");
    let at_login = add("Open at login", sel!(login:), "");
    unsafe {
        pause.setTarget(Some(&target));
        at_login.setTarget(Some(&target));
    }
    tick(&at_login, login(false));
    menu.addItem(&NSMenuItem::separatorItem(mtm));
    add("Quit Boardwalk", sel!(terminate:), "q");
    let item = NSStatusBar::systemStatusBar().statusItemWithLength(NSSquareStatusItemLength);
    if let Some(button) = item.button(mtm) {
        let icon = NSImage::imageWithSystemSymbolName_accessibilityDescription(ns_string!("figure.walk"), Some(ns_string!("Boardwalk")));
        button.setImage(icon.as_deref());
    }
    item.setMenu(Some(&menu));

    boardwalk::set(true);
    app.run();
}
