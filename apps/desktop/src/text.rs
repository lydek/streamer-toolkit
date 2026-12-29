//! Strings shown by the Rust side (tray, native error boxes). zh-TW only for now, kept in one place like the
//! web UI's resource files. A dialog words every error itself; the English original only goes to the log.

use std::io;

use host::{
    BackupError, HostError,
    db::{DbError, MigrateError},
};

use crate::data_folder::Fault;

pub const APP_NAME: &str = "Streamer Toolkit";
pub const TRAY_OPEN: &str = "開啟 Streamer Toolkit";
pub const TRAY_QUIT: &str = "結束";
pub const CHAT_WINDOW: &str = "桌面置頂聊天室";
pub const IMAGE_FILES: &str = "圖片";

/// The system's error as a sentence; the number stays for the ones with no words of their own, since a folder that
/// cannot be used may have no log to look in.
fn io_reason(error: &io::Error) -> String {
    if let Some(fault) = error.get_ref().and_then(|e| e.downcast_ref::<Fault>()) {
        return match fault {
            Fault::PathRequired => "--data-dir 後面要接資料夾路徑。",
            Fault::NoExeFolder => "找不到程式所在的資料夾。",
            Fault::InstanceBusy => "另一個程式正在建立這個資料夾的識別檔，請稍後再開啟。",
        }
        .to_owned();
    }
    match error.kind() {
        io::ErrorKind::PermissionDenied => "沒有存取權限。",
        io::ErrorKind::NotFound => "找不到這個路徑。",
        io::ErrorKind::AlreadyExists | io::ErrorKind::NotADirectory => "路徑上有同名的檔案。",
        io::ErrorKind::StorageFull => "磁碟空間不足。",
        io::ErrorKind::ReadOnlyFilesystem => "磁碟是唯讀的。",
        io::ErrorKind::InvalidInput | io::ErrorKind::InvalidFilename => "路徑格式不正確。",
        _ => {
            return match error.raw_os_error() {
                Some(code) => format!("讀寫失敗（系統錯誤 {code}）。"),
                None => "讀寫失敗。".to_owned(),
            };
        }
    }
    .to_owned()
}

fn backup_reason(error: &BackupError) -> String {
    match error {
        BackupError::TooLarge => "資料太多，超過備份的大小上限。",
        BackupError::NoSpace(needed) => {
            return format!(
                "磁碟空間不足，需要 {} MB 的可用空間。",
                needed.div_ceil(1024 * 1024)
            );
        }
        BackupError::Export(_) => "備份目前的資料時失敗。",
        BackupError::Invalid => "這不是備份檔，或檔案已損壞。",
        BackupError::DuplicateName => "備份檔裡有重複的檔名。",
        BackupError::ImageTooLarge => "備份檔裡有超過大小上限的圖片。",
        BackupError::NewerVersion => "這份備份是較新版本的程式做的，請先更新程式。",
        BackupError::Stage(_) => "讀取備份檔時失敗。",
        BackupError::NothingStaged => "找不到要還原的備份，請重新選擇備份檔。",
        BackupError::RestorePending => "另一個還原正在等待重新啟動。",
        BackupError::StagingChanged => "要還原的備份已被換掉，請重新選擇備份檔。",
        BackupError::Restore(_) => "還原時發生錯誤。",
        BackupError::Interrupted => "上次還原中途中斷，已放回原本的資料。請重新選擇備份檔。",
        BackupError::PutBack(_) | BackupError::MarkerLeft(_) => "檔案可能正被其他程式使用。",
        BackupError::IdDamaged(_) => "還原的記錄檔已損壞。",
        BackupError::Kept(_) => "找到上次還原留下的資料。",
    }
    .to_owned()
}

fn db_reason(error: &DbError) -> &'static str {
    match error {
        DbError::Open(_) => "資料庫打不開：檔案可能損壞、被其他程式使用，或沒有讀寫權限。",
        DbError::Backup(_) => "升級前的備份失敗，所以沒有升級。請確認磁碟還有空間。",
        DbError::Migrate(MigrateError::VersionMissing(_)) => {
            "這個資料庫是較新版本的程式建立的，請改用新版程式。"
        }
        DbError::Migrate(_) => "資料庫升級失敗。",
        DbError::DuplicateVersion(_) => "程式本身有錯（資料庫升級版本重複），請回報給開發者。",
    }
}

pub fn host_failed(error: &HostError) -> String {
    let reason = match error {
        HostError::PortInUse(port) => format!("連接埠 {port} 已被其他程式使用。"),
        HostError::Io(e) => io_reason(e),
    };
    format!("無法啟動本機服務，程式不會繼續執行：\n\n{reason}\n\n詳情記在資料夾 logs 的記錄檔。")
}

pub const OPENED_FROM_ZIP: &str = "請先把 zip 解壓縮，再開啟解壓縮出來的程式。\n\n直接從 zip 裡開啟時，設定與紀錄會存在 Windows 的暫存資料夾，之後會被刪除。";

pub const APP_FAILED: &str = "無法啟動程式。詳情記在資料夾 logs 的記錄檔。";

pub const CRASHED: &str = "程式發生錯誤，即將關閉，請重新開啟。\n\n詳情記在資料夾 logs 的記錄檔。";

pub fn data_folder_unusable(dir: &str, error: &io::Error) -> String {
    let error = io_reason(error);
    format!(
        "無法使用資料夾：\n{dir}\n\n{error}\n\n請把程式裝在自己可寫入的位置（例如使用者資料夾），或用 --data-dir 指定其他資料夾。"
    )
}

/// Dev builds only; never shown to streamers.
pub fn dev_refuses_folder(dir: &str, flag: &str) -> String {
    format!(
        "開發版不開啟不是由開發版建立的資料夾（可能是正式版的資料）：\n{dir}\n\n開發中的 migration 套用到正式版的資料庫後，正式版會無法開啟它。\n\n確定要用這份資料（例如複製出來的一份）時，加上 {flag}。"
    )
}

pub fn database_unusable(file: &str, error: &DbError) -> String {
    let error = db_reason(error);
    format!(
        "無法開啟或升級資料庫，程式不會繼續執行：\n{file}\n\n{error}\n\n升級前的備份在資料夾的 backups 裡；詳情記在 logs 的記錄檔。"
    )
}

pub const WEBVIEW_MISSING: &str = "找不到 Microsoft Edge WebView2 Runtime，無法開啟管理視窗。\n\nOverlay 仍會繼續運作。按「確定」後會開啟微軟的下載頁面；安裝 Evergreen Runtime 後，在系統匣選「開啟 Streamer Toolkit」即可。";

/// The title the restore notice is found by when it closes itself.
pub const RESTORING_TITLE: &str = "Streamer Toolkit：還原中";
pub const RESTORING: &str =
    "正在還原備份：先把目前的資料備份到資料夾的 backups 裡，再換上備份的資料。

資料很多時需要一點時間，完成後這個視窗會自己關閉。";

pub const RESTORED: &str = "已還原備份。

備份不含 Twitch 登入和 OBS 密碼：需要時請到設定頁重新登入 Twitch、重填 OBS 密碼。

還原前的資料已備份到資料夾的 backups 裡。如果原本的資料庫已損壞，備份會是 before-restore 開頭的資料夾，不能從設定頁還原。";

pub fn restore_failed(error: &BackupError) -> String {
    let error = backup_reason(error);
    format!(
        "無法還原備份，目前的資料沒有變動：

{error}

詳情記在資料夾 logs 的記錄檔。"
    )
}

pub fn restore_marker_left(dir: &str, error: &BackupError) -> String {
    let error = backup_reason(error);
    format!(
        "還原已結束，但無法刪除資料夾裡的 restore-pending 檔：
{dir}

{error}

請關閉可能正在使用這個資料夾的程式後手動刪除它。在那之前，每次啟動都會再顯示這則訊息，現在的資料不會變動。"
    )
}

pub fn restore_put_back_failed(dir: &str, error: &BackupError) -> String {
    let error = backup_reason(error);
    format!(
        "還原備份失敗，也無法放回原本的資料，程式不會繼續執行：
{dir}

{error}

原本的資料在資料夾的 restore-previous 裡，也備份在 backups 裡。請關閉可能正在使用這個資料夾的程式後再啟動，程式會再試一次放回原本的資料。"
    )
}

pub fn restore_id_damaged(dir: &str) -> String {
    format!(
        "上次還原備份的記錄檔已損壞，無法判斷還原做到哪裡，程式不會繼續執行：
{dir}

請刪除這個資料夾裡的 restore-pending 檔，再啟動程式。還原前的資料不會刪除，會移到資料夾的 backups 裡。"
    )
}

/// `moved`: to `backups/`, said once. Otherwise it is still where it was, and said again on every start.
pub fn restore_previous_kept(kept: &str, moved: bool) -> String {
    let stuck = if moved {
        ""
    } else {
        "\n\n這個資料夾目前無法移到 backups，每次啟動都會再提醒。請關閉正在使用它的程式，再重新啟動。"
    };
    format!(
        "上次還原備份沒有完成，還原前的資料保留在：
{kept}{stuck}

如果現在的資料不完整，請到設定頁還原 backups 裡最新的 before-restore 備份檔。如果那裡只有 before-restore 開頭的資料夾（當時的資料庫已損壞），不能從設定頁還原，請保留它。"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Stands for the English original, which only the log gets.
    const ENGLISH: &str = "something went wrong";

    fn worded(text: String) {
        assert!(!text.contains(ENGLISH), "{text}");
        for code in ["backup.", "db."] {
            assert!(!text.contains(code), "{text}");
        }
    }

    #[test]
    fn restore_dialogs_word_every_backup_error() {
        let english = || ENGLISH.to_owned();
        for error in [
            BackupError::TooLarge,
            BackupError::NoSpace(3 * 1024 * 1024),
            BackupError::Export(english()),
            BackupError::Invalid,
            BackupError::DuplicateName,
            BackupError::ImageTooLarge,
            BackupError::NewerVersion,
            BackupError::Stage(english()),
            BackupError::NothingStaged,
            BackupError::RestorePending,
            BackupError::StagingChanged,
            BackupError::Restore(english()),
            BackupError::Interrupted,
            BackupError::PutBack(english()),
            BackupError::MarkerLeft(english()),
            BackupError::IdDamaged(english()),
            BackupError::Kept(ENGLISH.into()),
        ] {
            worded(restore_failed(&error));
            worded(restore_marker_left("data", &error));
            worded(restore_put_back_failed("data", &error));
        }
        assert!(restore_failed(&BackupError::NoSpace(3 * 1024 * 1024)).contains("3 MB"));
    }

    #[test]
    fn the_dialog_for_kept_data_says_when_it_comes_back() {
        assert!(!restore_previous_kept("data", true).contains("每次啟動"));
        assert!(restore_previous_kept("data", false).contains("每次啟動"));
    }

    #[test]
    fn database_dialogs_word_every_error() {
        let dir = tempfile::tempdir().unwrap();
        // SQLite cannot create a file in a folder that is not there.
        let open = tauri::async_runtime::block_on(host::db::open(&dir.path().join("missing")))
            .map(|_| ())
            .unwrap_err();
        let opened = open.to_string();
        let text = database_unusable("toolkit.db", &open);
        assert!(!text.contains(&opened), "{text}");
        for error in [
            DbError::Backup(ENGLISH.to_owned()),
            DbError::Migrate(MigrateError::VersionMissing(1)),
            DbError::Migrate(MigrateError::Dirty(1)),
            DbError::DuplicateVersion(1),
        ] {
            worded(database_unusable("toolkit.db", &error));
        }
    }

    #[test]
    fn folder_and_host_dialogs_do_not_repeat_the_system() {
        let said = |kind| io::Error::new(kind, ENGLISH);
        for kind in [
            io::ErrorKind::PermissionDenied,
            io::ErrorKind::NotFound,
            io::ErrorKind::StorageFull,
            io::ErrorKind::Other,
        ] {
            worded(data_folder_unusable("data", &said(kind)));
            worded(host_failed(&HostError::Io(said(kind))));
        }
        for fault in [Fault::PathRequired, Fault::NoExeFolder, Fault::InstanceBusy] {
            let text = data_folder_unusable("data", &io::Error::other(fault));
            assert!(!text.contains(&fault.to_string()), "{text}");
        }
        let unknown = data_folder_unusable("data", &io::Error::from_raw_os_error(1450));
        assert!(unknown.contains("系統錯誤 1450"), "{unknown}");
        assert!(host_failed(&HostError::PortInUse(47810)).contains("47810"));
    }
}
