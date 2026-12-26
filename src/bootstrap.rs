use crate::{
    app,
    infra::storage::ini::IniFile,
    infra::{logging, windows as win},
    meta,
    services::preferences::Settings,
};
use std::path::PathBuf;
pub(crate) fn run(args: &[String]) {
    // like `SetWorkingDir %A_ScriptDir%`
    if let Some(dir) = win::current_exe().parent() {
        let _ = std::env::set_current_dir(dir);
    }

    let ini_path = PathBuf::from("setting.ini");
    let settings = Settings::from_ini(&IniFile::load(&ini_path));

    // `UAC()`: relaunch elevated unless non-admin mode is enabled
    if !settings.non_admin && !win::is_admin() && !args.iter().any(|a| a == "/restart") {
        if !win::relaunch_as_admin("/restart") {
            win::message_box_error(
                meta::NAME_ZH,
                "未获得管理员权限，无法启动自动演奏。\n\n\
                 请重新运行并在系统提示中选择「是」；\n\
                 如果只需要编辑和试听谱面，可在 setting.ini 的 [update] 段设置\n\
                 nonAdminMode=1 后再启动。",
            );
        }
        return;
    }

    // Single instance: a second launch (or an old copy still hiding in the
    // tray) must not open another main window / tray icon. Ask the running
    // instance to show its main window and exit this process instead.
    let Some(_single_instance) = win::acquire_single_instance() else {
        return;
    };
    let activate_event = _single_instance.activation_handle();
    if activate_event != 0 {
        std::thread::spawn(move || {
            while win::wait_for_activation_request(activate_event) {
                app::request_show_window();
            }
        });
    }

    logging::init(settings.log_level);
    let t = win::local_time();
    logging::write(&format!("启动于 {}-{:02}-{:02}", t.year, t.month, t.day), 0);

    win::timer_resolution_begin();
    let result = app::run();
    win::timer_resolution_end();
    logging::flush();
    if let Err(e) = result {
        logging::write(&format!("界面运行出错：{e}"), 0);
    }
}
