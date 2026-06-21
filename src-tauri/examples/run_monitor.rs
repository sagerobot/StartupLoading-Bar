use startup_loading_bar_lib::detector::enumerate_startup_apps;
use startup_loading_bar_lib::monitor::{run, MonitorConfig};

fn main() {
    let expected = enumerate_startup_apps();
    println!("Watching {} expected app(s). Ctrl+C to stop.", expected.len());
    run(&expected, std::collections::HashSet::new(), MonitorConfig::default(), |ev| {
        println!("{ev:?}");
    });
    println!("Done.");
}
