#![windows_subsystem = "windows"]

mod adblock;
mod browser;
mod config;
mod engine;
mod omnibox_engine;
mod pages;
mod state;
mod storage;
mod theme;
mod ui;
mod win32_util;

use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED};

fn main() {
    std::panic::set_hook(Box::new(|info| {
        win32_util::log_crash(&format!("PANIC: {}", info));
    }));

    win32_util::enable_per_monitor_dpi();

    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
    }

    if let Err(e) = browser::app::run() {
        win32_util::log_crash(&format!("FATAL: {}", e));
    }

    unsafe {
        CoUninitialize();
    }
}
