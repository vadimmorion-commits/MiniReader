#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use minireader::app::App;
use minireader::platform;
use minireader::store::{self, Store};

fn main() {
    let dir = store::data_dir();
    let store = Store::open(dir);
    let app = App::new(store);
    platform::run(app);
}
