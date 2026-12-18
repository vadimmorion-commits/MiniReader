// Отладочная проверка цепочки обновления без GUI:
//   MR_UPDATE_API=http://127.0.0.1:8765/release.json updprobe run
// Без аргумента — просто пишет «relaunched» рядом с exe (так видно, что после замены новый процесс запустился).
fn main() {
    if std::env::args().nth(1).as_deref() != Some("run") {
        let p = std::env::current_exe().unwrap().with_file_name("relaunched.txt");
        std::fs::write(p, "relaunched").unwrap();
        return;
    }
    println!("current = {}", minireader::update::current_version());
    let info = minireader::update::check();
    println!("check -> {:?}; error = {:?}", info, minireader::update::take_error());
    if let Some(info) = info {
        println!("install -> {}", minireader::update::install(&info));
        std::thread::sleep(std::time::Duration::from_millis(1500));
    }
}
