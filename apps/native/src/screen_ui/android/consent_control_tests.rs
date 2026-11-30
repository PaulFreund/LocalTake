//! The production checkbox under real pointer events. Backend consent resets
//! must still update its visible checked property after the first user click.
use super::*;
use slint::{
    LogicalPosition, LogicalSize,
    platform::{PointerEventButton, WindowEvent},
};

slint::slint! {
    import { AndroidScreenLiveConsent } from "ui/android-screen-live-consent.slint";
    export component ConsentHarness inherits Window {
        width: 360px; height: 80px;
        in-out property <bool> requested;
        out property <bool> visible-checked: control.checked;
        callback choose(bool);
        control := AndroidScreenLiveConsent {
            x: 0px; y: 0px; width: root.width; height: root.height;
            requested <=> root.requested;
            choose(enabled) => { root.choose(enabled); }
        }
    }
}

#[test]
fn backend_revoke_after_user_toggle_clears_actual_checkbox_without_granting_replacement() {
    ui_test(|_| {
        let app = ConsentHarness::new().unwrap();
        let events = Rc::new(RefCell::new(Vec::new()));
        let copy = events.clone();
        app.on_choose(move |enabled| copy.borrow_mut().push(enabled));
        app.show().unwrap();
        app.window().set_size(LogicalSize::new(360., 80.));
        let click = || {
            let position = LogicalPosition::new(20., 40.);
            app.window()
                .dispatch_event(WindowEvent::PointerMoved { position });
            app.window().dispatch_event(WindowEvent::PointerPressed {
                position,
                button: PointerEventButton::Left,
            });
            app.window().dispatch_event(WindowEvent::PointerReleased {
                position,
                button: PointerEventButton::Left,
            });
        };
        assert!(!app.get_visible_checked());
        click();
        assert!(app.get_requested() && app.get_visible_checked());
        assert_eq!(&*events.borrow(), &[true]);
        app.set_requested(false); // Native source replacement resets consent.
        assert!(!app.get_visible_checked());
        assert_eq!(
            &*events.borrow(),
            &[true],
            "backend reset is not a user grant"
        );
        click(); // One fresh explicit action, without an invisible off/on cycle.
        assert!(app.get_requested() && app.get_visible_checked());
        assert_eq!(&*events.borrow(), &[true, true]);
        app.set_requested(false);
        assert!(!app.get_visible_checked());
        app.hide().unwrap();
    });
}
