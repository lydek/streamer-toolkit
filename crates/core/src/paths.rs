//! Folder and file names inside the data folder, each written once.

pub const SETTINGS_FILE: &str = "settings.json";
pub const DB_FILE: &str = "toolkit.db";
/// SQLite's write-ahead files next to [`DB_FILE`].
pub const DB_WAL_FILE: &str = "toolkit.db-wal";
pub const DB_SHM_FILE: &str = "toolkit.db-shm";
pub const TEMPLATES: &str = "templates";
pub const SOUNDS: &str = "sounds";
pub const MUSIC: &str = "music";
pub const MEDIA: &str = "media";
/// Check-in card images, and the check-in animation packs under [`TEMPLATES`].
pub const CHECKIN: &str = "checkin";
pub const CREDITS: &str = "credits";
pub const MIC_AVATAR: &str = "mic-avatar";
pub const CACHE: &str = "cache";
pub const LOGS: &str = "logs";
