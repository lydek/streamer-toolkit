fn main() {
    // App commands must be declared so each one needs an explicit capability grant.
    tauri_build::try_build(tauri_build::Attributes::new().app_manifest(
        tauri_build::AppManifest::new().commands(&[
            "retry_with_port",
            "get_admin_token",
            "open_twitch_activate",
            "open_twitch_page",
            "open_download_page",
            "open_twitch_chat",
            "open_twitch_automod",
            "open_logs_folder",
            "close_hint",
            "open_chat_window",
            "chat_window_hotkey_taken",
            "capture_hotkeys",
            "pick_vtuber_plus_folder",
            "pick_image_file",
        ]),
    ))
    .expect("failed to run tauri-build");
}
