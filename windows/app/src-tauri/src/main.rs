// Prevents an extra console window on Windows in release builds. Do not remove.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

// Tauri adds the Common Controls v6 manifest to binaries only. Without it
// Windows cannot resolve TaskDialogIndirect before the test harness starts.
#[cfg(test)]
include!("lib.rs");

#[cfg(not(test))]
fn main() {
    limita_lib::run()
}
