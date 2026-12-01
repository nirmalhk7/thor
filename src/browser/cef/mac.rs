use std::cell::{Cell, RefCell};

use ::cef::application_mac::{CefAppProtocol, CrAppControlProtocol, CrAppProtocol};
use objc2::runtime::{AnyObject, Bool, NSObjectProtocol, ProtocolObject};
use objc2::{define_class, msg_send, ClassType, DefinedClass, MainThreadMarker};
use objc2_app_kit::{
    NSApp, NSApplication, NSApplicationDelegate, NSEvent, NSEventModifierFlags, NSEventType,
};
use objc2_cef as objc2;
use objc2_foundation::{NSArray, NSURL};

use super::{host, launch_links::LaunchLinks};

thread_local! {
    static LINKS: RefCell<LaunchLinks> = const { RefCell::new(LaunchLinks::Starting(Vec::new())) };
}

fn queue_link(url: String) {
    if !host::queue_action(host::Action::OpenExternalLink(url)) {
        crate::thor_warn!("thor::cef", "Could not queue an external web link");
    }
}

pub(super) fn browser_window_ready() {
    let pending = LINKS.with(|links| links.borrow_mut().window_ready());
    for url in pending {
        queue_link(url);
    }
}

fn shortcut_action(key_code: u16, modifiers: NSEventModifierFlags) -> Option<super::host::Action> {
    if !modifiers.contains(NSEventModifierFlags::Command) {
        return None;
    }
    match key_code {
        40 if modifiers.contains(NSEventModifierFlags::Shift) => Some(super::host::Action::Toolbox),
        40 => Some(super::host::Action::Sites),
        3 if !modifiers.intersects(NSEventModifierFlags::Shift | NSEventModifierFlags::Option) => {
            Some(super::host::Action::Find)
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn command_k_opens_sites_and_command_shift_k_opens_toolbox() {
        let command = NSEventModifierFlags::Command;
        assert!(matches!(
            shortcut_action(40, command),
            Some(super::super::host::Action::Sites)
        ));
        assert!(matches!(
            shortcut_action(40, command | NSEventModifierFlags::Shift),
            Some(super::super::host::Action::Toolbox)
        ));
        assert!(shortcut_action(40, NSEventModifierFlags::Shift).is_none());
        assert!(shortcut_action(39, command).is_none());
    }

    #[test]
    fn command_f_reaches_find_from_native_focus() {
        let command = NSEventModifierFlags::Command;
        assert!(matches!(
            shortcut_action(3, command),
            Some(super::super::host::Action::Find)
        ));
        assert!(shortcut_action(3, command | NSEventModifierFlags::Shift).is_none());
        assert!(shortcut_action(3, command | NSEventModifierFlags::Option).is_none());
    }
}

#[derive(Default)]
pub struct ApplicationState {
    sending_event: Cell<Bool>,
}

define_class!(
    #[unsafe(super(NSApplication))]
    #[ivars = ApplicationState]
    pub struct ThorApplication;

    impl ThorApplication {
        #[unsafe(method(sendEvent:))]
        unsafe fn send_event(&self, event: &NSEvent) {
            if event.r#type() == NSEventType::KeyDown && !event.isARepeat() {
                if let Some(action) = shortcut_action(event.keyCode(), event.modifierFlags()) {
                    super::host::queue_action(action);
                    return;
                }
            }
            let previous = self.ivars().sending_event.replace(Bool::YES);
            let _: () = unsafe { msg_send![super(self), sendEvent: event] };
            self.ivars().sending_event.set(previous);
        }

        #[unsafe(method(terminate:))]
        unsafe fn terminate(&self, _sender: Option<&AnyObject>) {
            super::host::close_window();
        }
    }

    unsafe impl NSObjectProtocol for ThorApplication {}

    unsafe impl NSApplicationDelegate for ThorApplication {
        #[allow(non_snake_case)]
        #[unsafe(method(application:openURLs:))]
        fn application_openURLs(&self, _application: &NSApplication, urls: &NSArray<NSURL>) {
            for index in 0..urls.count() {
                let url = urls.objectAtIndex(index);
                let Some(scheme) = url.scheme() else {
                    continue;
                };
                let scheme = scheme.to_string();
                if !(scheme.eq_ignore_ascii_case("http") || scheme.eq_ignore_ascii_case("https"))
                    || url.host().is_none_or(|host| host.is_empty())
                {
                    continue;
                }
                let Some(url) = url.absoluteString() else {
                    continue;
                };
                if let Some(url) = LINKS.with(|links| links.borrow_mut().receive(url.to_string())) {
                    queue_link(url);
                }
            }
        }
    }

    unsafe impl CrAppProtocol for ThorApplication {
        #[unsafe(method(isHandlingSendEvent))]
        unsafe fn is_handling_send_event(&self) -> Bool {
            self.ivars().sending_event.get()
        }
    }

    unsafe impl CrAppControlProtocol for ThorApplication {
        #[unsafe(method(setHandlingSendEvent:))]
        unsafe fn set_handling_send_event(&self, value: Bool) {
            self.ivars().sending_event.set(value);
        }
    }

    unsafe impl CefAppProtocol for ThorApplication {}
);

pub fn initialize() -> anyhow::Result<()> {
    let main_thread = MainThreadMarker::new()
        .ok_or_else(|| anyhow::anyhow!("CEF must start on the main thread"))?;
    let _: *mut AnyObject = unsafe { msg_send![ThorApplication::class(), sharedApplication] };
    let app = NSApp(main_thread)
        .downcast::<ThorApplication>()
        .map_err(|_| {
            anyhow::anyhow!("NSApplication was initialized before Thor's CEF application")
        })?;
    // AppKit can deliver the first URL before CEF creates the browser window.
    app.setDelegate(Some(ProtocolObject::from_ref(&*app)));
    Ok(())
}
