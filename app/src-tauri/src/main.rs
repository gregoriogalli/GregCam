// Niente finestra di console su Windows in release.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    gregcam_app_lib::run()
}
