#![windows_subsystem = "windows"]
mod ui;
fn main() -> windows::core::Result<()> {
    ui::run()
}
