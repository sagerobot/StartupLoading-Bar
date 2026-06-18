use startup_loading_bar_lib::detector::enumerate_startup_apps;

fn main() {
    let apps = enumerate_startup_apps();
    println!("Detected {} startup app(s):", apps.len());
    for (i, a) in apps.iter().enumerate() {
        println!("  {:>2}. {:<24} {}  [{:?}]", i + 1, a.name, a.exe_path, a.source);
    }
}
