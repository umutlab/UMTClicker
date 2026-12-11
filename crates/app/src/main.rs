#![windows_subsystem = "windows"]

mod controls;
mod draw;
mod hooks;
mod indicator;
mod instance;
mod logic;
mod paths;
mod snow;
mod sound;
mod theme;
mod ui;
mod update;
mod view;
mod widgets;

fn main() {
    if let Err(error) = ui::run() {
        ui::show_error(&error.to_string());
    }
}
