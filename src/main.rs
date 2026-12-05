#![cfg_attr(not(test), windows_subsystem = "windows")]

mod app;
mod autostart;
mod engine;
mod file_info;
mod i18n;
mod icon_snapshot;
mod identity;
mod instance;
mod known_folders;
mod menu;
mod notify_icons;
mod paths;
mod registry;
mod settings;
mod sync;
mod theme;
mod tray;
mod update;
mod watcher;
mod wide;

use std::env;
use std::process::ExitCode;

use windows_sys::Win32::System::LibraryLoader::{
    LOAD_LIBRARY_SEARCH_SYSTEM32, SetDefaultDllDirectories,
};

use settings::Settings;

// Constants
const ONCE_ARGUMENT: &str = "--once";

// Entry point
fn main() -> ExitCode {
    unsafe {
        SetDefaultDllDirectories(LOAD_LIBRARY_SEARCH_SYSTEM32);
    }
    if env::args()
        .skip(1)
        .any(|argument| argument == ONCE_ARGUMENT)
    {
        return run_once();
    }
    let Some(_instance) = instance::acquire() else {
        app::signal_running_instance();
        return ExitCode::SUCCESS;
    };
    app::run()
}

fn run_once() -> ExitCode {
    let mut settings = Settings::load();
    match sync::synchronize(&mut settings) {
        Ok(_) => ExitCode::SUCCESS,
        Err(_) => ExitCode::FAILURE,
    }
}
