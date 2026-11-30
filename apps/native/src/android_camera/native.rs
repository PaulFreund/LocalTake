//! The exact selected Activity stays alive through its source's actual join.
use super::*;
use slint::android::AndroidApp;

pub(super) fn builder(app: AndroidApp) -> Builder {
    Arc::new(move |id, admission| {
        // Metadata only; no camera opens here. Unknown orientation keeps the
        // landscape request, which then reports its actual format result.
        let portrait = super::super::android_cameras::decode_id(&id)
            .ok()
            .and_then(|raw| super::super::android_platform::camera_orientation_on(&app, &raw))
            .is_some_and(|angle| angle % 180 != 0);
        let (live_app, live_id, live_admission) = (app.clone(), id.clone(), admission.clone());
        let original_app = app.clone();
        Routes {
            original: Arc::new(move |plan, settings, input| {
                admission.check()?;
                let (app, id, admission) = (original_app.clone(), id.clone(), admission.clone());
                video_source::Source::spawn(plan, settings, input, move |control| {
                    video_source::android::run_scoped(app, &id, control, Some(admission))
                })
            }),
            live: Arc::new(move |origin| {
                live_admission.check()?;
                let (app, id, admission) =
                    (live_app.clone(), live_id.clone(), live_admission.clone());
                let mut settings = video_source::live_settings();
                if portrait {
                    std::mem::swap(&mut settings.width, &mut settings.height);
                }
                video_source::Source::spawn_live(origin, settings, move |control| {
                    video_source::android::run_scoped(app, &id, control, Some(admission))
                })
            }),
            portrait,
        }
    })
}
