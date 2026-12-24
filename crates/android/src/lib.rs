#![cfg(target_os = "android")]

#[allow(unsafe_code, reason = "the activity looks its entry point up by name")]
#[unsafe(no_mangle)]
extern "Rust" fn android_main(app: gpui_android::AndroidApp) {
    if let Some(dir) = app.internal_data_path() {
        sone_kit::persist::set_data_dir(dir);
    }
    gpui_android::init(app);
    log::set_max_level(log::LevelFilter::Error);
    if let Err(err) = sone::run() {
        log::error!("Sone failed to start: {err:#}");
    }
}
