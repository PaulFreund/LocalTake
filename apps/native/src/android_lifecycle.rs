//! A small Activity/window gate. Callbacks only update the existing coalesced
//! signal; the session actor retains every actual worker and performs the joins.
use localtake_native_core::Lifecycle;

#[derive(Clone, Copy)]
pub(crate) enum Event {
    Resume,
    Pause,
    PickerPause,
    Stop,
    InitWindow,
    TerminateWindow,
    Destroy,
}

pub(crate) struct Activity {
    signal: Lifecycle,
    resumed: bool,
    dialog: bool,
    window: bool,
    destroyed: bool,
}
impl Activity {
    pub(crate) fn new() -> Self {
        Self {
            signal: Lifecycle::initially_suspended(),
            resumed: false,
            dialog: false,
            window: false,
            destroyed: false,
        }
    }
    pub(crate) fn signal(&self) -> Lifecycle {
        self.signal.clone()
    }
    pub(crate) fn event(&mut self, event: Event) {
        if self.destroyed {
            return;
        }
        match event {
            Event::Resume => {
                self.resumed = true;
                self.dialog = false;
            }
            Event::PickerPause => {
                self.dialog = self.resumed && self.window;
                self.resumed = false;
            }
            Event::Pause | Event::Stop => {
                self.resumed = false;
                self.dialog = false;
            }
            Event::InitWindow => self.window = true,
            Event::TerminateWindow => {
                self.window = false;
                self.dialog = false;
            }
            Event::Destroy => self.destroyed = true,
        }
        if self.resumed && self.window && !self.destroyed {
            self.signal.resume();
        } else if self.dialog && self.window && !self.destroyed {
            self.signal.block_for_dialog();
        } else {
            self.signal.suspend();
        }
    }
}

#[cfg(target_os = "android")]
impl Activity {
    pub(crate) fn poll(&mut self, event: &slint::android::android_activity::PollEvent<'_>) {
        use slint::android::android_activity::{MainEvent, PollEvent};
        let PollEvent::Main(event) = event else {
            return;
        };
        let event = match event {
            MainEvent::Resume { .. } => Event::Resume,
            MainEvent::Pause if super::screen_ui::picker_pending() => Event::PickerPause,
            MainEvent::Pause => Event::Pause,
            MainEvent::Stop => Event::Stop,
            MainEvent::InitWindow { .. } => Event::InitWindow,
            MainEvent::TerminateWindow { .. } => Event::TerminateWindow,
            MainEvent::Destroy => Event::Destroy,
            // Focus and keyboard changes are not Activity suspension. Slint owns
            // input, redraw, configuration and platform save-state processing.
            _ => return,
        };
        self.event(event);
        super::android_camera::lifecycle(event);
        super::screen_ui::lifecycle(event);
        if matches!(event, Event::Resume) {
            super::android_platform::refresh_permission_ui();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn first_activation_requires_both_resume_and_window_in_either_order() {
        for events in [
            [Event::Resume, Event::InitWindow],
            [Event::InitWindow, Event::Resume],
        ] {
            let mut activity = Activity::new();
            let signal = activity.signal();
            assert!(signal.is_suspended());
            activity.event(events[0]);
            assert!(signal.is_suspended());
            activity.event(events[1]);
            assert!(!signal.is_suspended());
            assert_eq!(signal.interruption_count(), 0);
        }
    }
    #[test]
    fn background_window_loss_and_return_coalesce_but_never_resume_without_window() {
        let mut activity = Activity::new();
        let signal = activity.signal();
        activity.event(Event::InitWindow);
        activity.event(Event::Resume);
        for event in [
            Event::Pause,
            Event::Stop,
            Event::TerminateWindow,
            Event::Pause,
        ] {
            activity.event(event);
        }
        assert_eq!(signal.interruption_count(), 1);
        activity.event(Event::Resume);
        assert!(signal.is_suspended());
        activity.event(Event::InitWindow);
        assert!(!signal.is_suspended());
        assert_eq!(signal.interruption_count(), 1);
        // A fast window-only interruption remains observable after its return.
        activity.event(Event::TerminateWindow);
        activity.event(Event::InitWindow);
        assert!(!signal.is_suspended());
        assert_eq!(signal.interruption_count(), 2);
    }
    #[test]
    fn destroyed_activity_cannot_be_reactivated_by_late_callbacks() {
        let mut activity = Activity::new();
        let signal = activity.signal();
        activity.event(Event::InitWindow);
        activity.event(Event::Resume);
        activity.event(Event::Destroy);
        for event in [Event::Resume, Event::InitWindow, Event::Destroy] {
            activity.event(event);
        }
        assert!(signal.is_suspended());
        assert_eq!(signal.interruption_count(), 1);
        drop(activity);
        assert!(signal.is_suspended());
    }
    #[test]
    fn exact_picker_pause_blocks_without_room_interruption_until_real_background() {
        for interrupt in [
            Event::Pause,
            Event::Stop,
            Event::TerminateWindow,
            Event::Destroy,
            Event::PickerPause,
        ] {
            let mut activity = Activity::new();
            let signal = activity.signal();
            activity.event(Event::InitWindow);
            activity.event(Event::Resume);
            activity.event(Event::PickerPause);
            assert!(signal.is_suspended());
            assert_eq!(signal.interruption_count(), 0);
            activity.event(interrupt);
            assert!(signal.is_suspended());
            assert_eq!(signal.interruption_count(), 1);
        }
        let mut activity = Activity::new();
        let signal = activity.signal();
        activity.event(Event::InitWindow);
        activity.event(Event::Resume);
        activity.event(Event::PickerPause);
        activity.event(Event::Resume);
        assert!(!signal.is_suspended());
        assert_eq!(signal.interruption_count(), 0);
        activity.event(Event::Pause);
        activity.event(Event::Resume);
        assert_eq!(signal.interruption_count(), 1);
    }
}
