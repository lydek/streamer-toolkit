use super::*;
use crate::infrastructure::db::tests::{chat, count, pool, wait_for_count};
use axum::{body::Body, http::Request};
use toolkit_core::{events::Source, outbox::Outbox, settings::CheckinSettings};
use tower::ServiceExt;

mod admin_routes;
mod card_overlay;
mod failed_writes;
mod redemption_checkins;

/// Knows no profile images.
pub(crate) struct NoProfiles;
impl ProfileImages for NoProfiles {
    fn profile_image<'a>(
        &'a self,
        _: &'a str,
    ) -> std::pin::Pin<Box<dyn std::future::Future<Output = Option<String>> + Send + 'a>> {
        Box::pin(async { None })
    }
}

/// A screen that shows nothing.
pub(crate) fn quiet_screen() -> Screen {
    Screen {
        changed: Arc::new(|_| {}),
        show_card: Arc::new(|_, _| {}),
        hide_card: Arc::new(|| {}),
        profiles: Arc::new(NoProfiles),
        timing: Timing::default(),
        presenter: presenter(),
    }
}

/// The pause between items in tests.
const GAP: std::time::Duration = std::time::Duration::from_millis(20);

/// A presentation queue whose overlays are always open.
fn presenter() -> Arc<Presenter> {
    Presenter::start(GAP, |_| true)
}

/// The zone the tests' dates are written for; the default is the computer's.
const ZONE: &str = "Asia/Taipei";

/// The default settings, judging days in [`ZONE`].
pub(crate) fn zoned_settings() -> CheckinSettings {
    CheckinSettings {
        time_zone: ZONE.into(),
        ..CheckinSettings::default()
    }
}

/// The commands for a service in `dir`, which first gets [`ZONE`] saved for that service to load.
pub(crate) fn zoned_commands(dir: &std::path::Path) -> Arc<toolkit_core::commands::CommandTable> {
    toolkit_core::settings::update(dir, |s| s.checkin.time_zone = ZONE.into()).unwrap();
    crate::application::test_commands(dir)
}

/// `start` with a bus of its own, no profile images and default timing, judging days in [`ZONE`].
fn start_quiet(
    pool: SqlitePool,
    bus: Arc<EventBus>,
    modules: Arc<Modules>,
    dir: PathBuf,
) -> CheckinService {
    start(
        pool,
        bus,
        modules,
        dir.clone(),
        Arc::new(NoProfiles),
        sounds(&dir),
        Timing::default(),
        presenter(),
        zoned_commands(&dir),
        || {},
    )
}

/// The sound settings in `dir`.
fn sounds(dir: &std::path::Path) -> Arc<SoundService> {
    Arc::new(SoundService::new(
        dir.to_path_buf(),
        Arc::new(Modules::load(dir.to_path_buf())),
        Arc::new(EventBus::default()),
        presenter(),
    ))
}
