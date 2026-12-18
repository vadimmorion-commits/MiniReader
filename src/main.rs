#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use minireader::app::App;
use minireader::platform;
use minireader::store::{self, Store};

fn main() {
    // GDI+ — до всего остального: Store::open может загрузить pdfium (обложки PDF),
    // а он стартует GDI+ сам; если первым стартует он, наши скругления и иконки пропадают.
    platform::init_gdiplus();
    let dir = store::data_dir();
    let store = Store::open(dir);
    let app = App::new(store);
    platform::run(app);
}
