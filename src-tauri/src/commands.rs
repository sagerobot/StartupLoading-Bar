use std::collections::HashMap;
use std::sync::Mutex;
use std::os::windows::process::CommandExt;

use serde::Serialize;

use crate::config::Config;
use crate::detector::relevance::enumerate_candidates;
use crate::history::BootHistory;
use crate::icons::icons_for;
use crate::monitor::MonitorEvent;

/// Suppress a transient console window when spawning helper processes.
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[derive(Serialize)]
pub struct AppView {
    pub id: String,
    pub name: String,
    pub provisional: bool,
}

/// id -> exe_path for the current candidate set, so get_icons can extract by id.
#[derive(Default)]
pub struct AppPaths(pub Mutex<HashMap<String, String>>);

/// What the monitor has reported so far. The monitor starts before the overlay
/// page has loaded, and events emitted before the page listens are lost, so the
/// page reads this once it is listening.
#[derive(Default, Clone, Serialize)]
pub struct MonitorSnapshot {
    pub launched: Vec<String>,
    pub ready: Option<MonitorEvent>,
}

#[derive(Default)]
pub struct MonitorState(pub Mutex<MonitorSnapshot>);

impl MonitorState {
    pub fn record(&self, ev: &MonitorEvent) {
        let mut snapshot = self.0.lock().unwrap();
        match ev {
            MonitorEvent::AppLaunched { id } => snapshot.launched.push(id.clone()),
            MonitorEvent::Ready { .. } => snapshot.ready = Some(ev.clone()),
            MonitorEvent::Progress { .. } => {}
        }
    }
}

#[tauri::command]
pub fn get_monitor_state(state: tauri::State<MonitorState>) -> MonitorSnapshot {
    state.0.lock().unwrap().clone()
}

// Commands that scan the registry, Task Scheduler or exe files are `async` so
// they run off the main thread and never freeze the windows.

/// Candidate apps (no icons — fast first paint), each flagged confirmed/provisional.
#[tauri::command(async)]
pub fn get_startup_apps(paths: tauri::State<AppPaths>) -> Vec<AppView> {
    let candidates = enumerate_candidates();
    let ids: Vec<String> = candidates.iter().map(|a| a.id.clone()).collect();
    let history = BootHistory::load();
    let confirmation = history.classify(&ids);
    let predicted = history.predicted_order(&ids);

    *paths.0.lock().unwrap() =
        candidates.iter().map(|a| (a.id.clone(), a.exe_path.clone())).collect();

    // Reorder candidates to the predicted launch order so the bar starts apps
    // near their eventual positions.
    let mut by_id: HashMap<String, crate::detector::types::ExpectedApp> =
        candidates.into_iter().map(|a| (a.id.clone(), a)).collect();

    let apps: Vec<AppView> = predicted
        .into_iter()
        .filter_map(|id| {
            by_id.remove(&id).map(|a| AppView {
                provisional: confirmation.provisional.contains(&a.id),
                id: a.id,
                name: a.name,
            })
        })
        .collect();

    let cfg = Config::load();
    apply_overrides(apps, &cfg.name_overrides, &cfg.hidden_apps)
}

/// id -> exe_path for the Startup Manager's entries (includes disabled apps,
/// which the overlay's AppPaths never sees). Populated by list_startup_entries.
#[derive(Default)]
pub struct ManagerPaths(pub Mutex<HashMap<String, String>>);

/// Pure join of requested ids against a id→path map (known ids only).
pub(crate) fn collect_icon_items(
    ids: Vec<String>,
    map: &HashMap<String, String>,
) -> Vec<(String, String)> {
    ids.into_iter()
        .filter_map(|id| map.get(&id).map(|p| (id.clone(), p.clone())))
        .collect()
}

/// Icons for manager rows by id (parallel extraction). id -> PNG data URL.
#[tauri::command(async)]
pub fn get_manager_icons(
    ids: Vec<String>,
    paths: tauri::State<ManagerPaths>,
) -> HashMap<String, String> {
    let items = {
        let map = paths.0.lock().unwrap();
        collect_icon_items(ids, &map)
    };
    icons_for(&items)
}

/// Icons for the requested ids (extracted in parallel). id -> PNG data URL.
#[tauri::command(async)]
pub fn get_icons(ids: Vec<String>, paths: tauri::State<AppPaths>) -> HashMap<String, String> {
    let map = paths.0.lock().unwrap();
    let items: Vec<(String, String)> = ids
        .into_iter()
        .filter_map(|id| map.get(&id).map(|p| (id.clone(), p.clone())))
        .collect();
    drop(map);
    icons_for(&items)
}

#[tauri::command]
pub fn get_config() -> Config {
    Config::load()
}

/// `Config::update` with the error shape commands return.
fn update_config(change: impl FnOnce(&mut Config)) -> Result<(), String> {
    Config::update(change).map(|_| ()).map_err(|e| e.to_string())
}

/// Persist the user's chosen theme. The frontend sends a known theme id; an
/// unknown id is still saved (the renderer falls back to the default theme).
#[tauri::command]
pub fn set_theme(theme: String) -> Result<(), String> {
    update_config(|cfg| cfg.theme = theme)
}

/// Persist the loading-bar fill sweep feel. Unknown values normalize to "balanced".
#[tauri::command]
pub fn set_fill_feel(feel: String) -> Result<(), String> {
    let feel = match feel.as_str() {
        "snappy" | "balanced" | "smooth" => feel,
        _ => "balanced".to_string(),
    };
    update_config(|cfg| cfg.fill_feel = feel)
}

/// Normalize a manager-sort key; unknown values fall back to "name".
pub(crate) fn norm_sort(sort: &str) -> String {
    match sort {
        "time" | "impact" | "name" => sort.to_string(),
        _ => "name".to_string(),
    }
}

/// Persist the Startup Manager's sort choice so it's restored next open.
#[tauri::command]
pub fn set_manager_sort(sort: String) -> Result<(), String> {
    update_config(|cfg| cfg.manager_sort = norm_sort(&sort))
}

/// Persist per-theme parameter overrides for one theme (replacing that theme's
/// map; an empty map clears its customizations). Values are stored verbatim —
/// the renderer ignores anything that isn't valid CSS.
#[tauri::command]
pub fn set_theme_overrides(
    theme: String,
    overrides: std::collections::HashMap<String, String>,
) -> Result<(), String> {
    update_config(|cfg| {
        if overrides.is_empty() {
            cfg.theme_overrides.remove(&theme);
        } else {
            cfg.theme_overrides.insert(theme, overrides);
        }
    })
}

/// Map a known settings key to (program, args). Pure + unit-tested.
fn system_target_argv(key: &str) -> Option<(&'static str, &'static [&'static str])> {
    match key {
        "startup-apps" => Some(("explorer.exe", &["ms-settings:startupapps"])),
        "startup-folder" => Some(("explorer.exe", &["shell:startup"])),
        "power" => Some(("explorer.exe", &["ms-settings:powersleep"])),
        "power-classic" => Some(("control.exe", &["powercfg.cpl"])),
        _ => None,
    }
}

/// Open a known Windows settings target by key (used by the Control Center's
/// Startup section). Returns an error for unknown keys; never blocks.
#[tauri::command]
pub fn open_system_target(key: String) -> Result<(), String> {
    let (program, args) = system_target_argv(&key).ok_or_else(|| format!("unknown target: {key}"))?;
    std::process::Command::new(program)
        .args(args)
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()
        .map(|_| ())
        .map_err(|e| e.to_string())
}

/// Vertical edge the bar anchors to.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Anchor { Top, Bottom }
/// Whether placement uses the taskbar-excluding work area or the full monitor.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Bounds { WorkArea, FullMonitor }

pub fn parse_anchor(s: &str) -> Anchor {
    if s == "bottom" { Anchor::Bottom } else { Anchor::Top }
}
pub fn parse_bounds(s: &str) -> Bounds {
    if s == "full-monitor" { Bounds::FullMonitor } else { Bounds::WorkArea }
}

/// Physical-pixel rect (x, y, width, height) for the overlay window. The window
/// spans the full width of the chosen area and is exactly tall enough for the
/// bar plus completion chip; the bar itself is offset from the anchored edge in
/// CSS. The page lays out in logical px, so offset and band are scaled by the
/// monitor's DPI `scale`. Bottom anchor pins the window's bottom to the area's
/// bottom edge, so "work-area + bottom" sits above the taskbar automatically.
pub fn overlay_rect(
    monitor_pos: (i32, i32),
    monitor_size: (u32, u32),
    work_pos: (i32, i32),
    work_size: (u32, u32),
    anchor: Anchor,
    bounds: Bounds,
    offset_px: u32,
    scale: f64,
) -> (i32, i32, u32, u32) {
    const BAND: u32 = 140; // room for the 68px bar + completion chip/glow
    let (rx, ry, rw, rh) = match bounds {
        Bounds::WorkArea => (work_pos.0, work_pos.1, work_size.0, work_size.1),
        Bounds::FullMonitor => (monitor_pos.0, monitor_pos.1, monitor_size.0, monitor_size.1),
    };
    let height = ((offset_px + BAND) as f64 * scale).ceil() as u32;
    let y = match anchor {
        Anchor::Top => ry,
        Anchor::Bottom => ry + rh as i32 - height as i32,
    };
    (rx, y, rw, height)
}

/// Make the overlay click-through, span the chosen edge of the primary monitor,
/// and show it. Shared by the boot path (lib.rs setup) and the preview command so
/// the positioning isn't duplicated. Best-effort: each step's error is ignored.
pub fn position_and_show_overlay(win: &tauri::WebviewWindow) {
    let _ = win.set_ignore_cursor_events(true); // click-through
    let cfg = crate::config::Config::load();
    // Not `current_monitor`: Windows places a new window on whichever monitor the
    // app was launched from.
    if let Ok(Some(monitor)) = win.primary_monitor() {
        let ms = monitor.size();
        let mp = monitor.position();
        let wa = monitor.work_area();
        let (x, y, w, h) = overlay_rect(
            (mp.x, mp.y),
            (ms.width, ms.height),
            (wa.position.x, wa.position.y),
            (wa.size.width, wa.size.height),
            parse_anchor(&cfg.bar_anchor),
            parse_bounds(&cfg.bar_bounds),
            cfg.bar_offset_px,
            monitor.scale_factor(),
        );
        // Position first: crossing to a monitor with another DPI rescales the
        // window, which would undo a size set beforehand.
        let _ = win.set_position(tauri::PhysicalPosition { x, y });
        let _ = win.set_size(tauri::PhysicalSize { width: w, height: h });
    }
    let _ = win.show();
}

/// Build the overlay window (label "overlay") at `url` with the standard
/// transparent/click-through-ready properties. Caller positions+shows it.
fn build_overlay_window(app: &tauri::AppHandle, url: &str) -> tauri::Result<tauri::WebviewWindow> {
    use tauri::{WebviewUrl, WebviewWindowBuilder};
    WebviewWindowBuilder::new(app, "overlay", WebviewUrl::App(url.into()))
        .title("Startup Loading Bar")
        .transparent(true)
        .decorations(false)
        .always_on_top(true)
        .skip_taskbar(true)
        .shadow(false)
        .resizable(false)
        .focused(false)
        .visible(false)
        .inner_size(600.0, 120.0)
        .build()
}

/// Recreate the overlay window in DEMO mode so the Control Center can preview
/// the loading bar's look. Builds off the main thread (WebView2 `build()`
/// deadlocks on the main thread) and reuses the "overlay" label with a `?demo=1`
/// flag so `main.ts` plays a simulated cycle instead of waiting on the monitor.
/// If a preview is already on screen, it restarts the cycle in place.
#[tauri::command]
pub fn preview_overlay(app: tauri::AppHandle) {
    std::thread::spawn(move || {
        use tauri::Manager;

        if let Some(win) = app.get_webview_window("overlay") {
            // Already showing (mid-demo): restart the cycle without rebuilding
            // the window (avoids a same-label destroy/build race).
            position_and_show_overlay(&win);
            let _ = win.eval("window.location.reload()");
            return;
        }

        match build_overlay_window(&app, "index.html?demo=1") {
            Ok(win) => position_and_show_overlay(&win),
            Err(e) => eprintln!("[control] preview_overlay build failed: {e}"),
        }
    });
}

/// Called by the overlay frontend once the loading bar's completion sequence
/// finishes. Transitions this boot process into the resident tray app instead
/// of letting the window close (which would exit). Shows the dashboard on first
/// run or when `post_boot == "show"`.
#[tauri::command]
pub fn finish_overlay(app: tauri::AppHandle) {
    // Tauri runs sync commands on the MAIN thread. Building a WebView2 window
    // blocks the calling thread until the main event loop drives creation, so
    // building on the main thread deadlocks (the loop can't pump while blocked)
    // and the dashboard comes up blank. Do the resident transition — which
    // creates the dashboard window — on a separate OS thread so `build()`
    // dispatches to the free main loop. (`--control` avoids this by building in
    // `.setup()`, before the loop starts.)
    std::thread::spawn(move || leave_overlay(&app, &Config::load()));
}

/// Drop the overlay window and carry on as the resident tray app. Must not be
/// called on the main thread (see `finish_overlay`).
pub fn leave_overlay(app: &tauri::AppHandle, cfg: &Config) {
    use tauri::Manager;
    let show = crate::control::should_show_dashboard(cfg.onboarded, &cfg.post_boot);
    // Mark resident before destroying the overlay (the last window) so the exit
    // guard keeps the process alive during the gap before the dashboard exists.
    crate::control::mark_resident();
    if let Some(overlay) = app.get_webview_window("overlay") {
        let _ = overlay.destroy();
    }
    crate::control::go_resident(app, show);
}

/// Persist the user's onboarding choices, mark onboarded, then perform the close
/// they just triggered (hide to tray, or quit). Inputs are sanitized to the two
/// allowed values each.
#[tauri::command]
pub fn complete_onboarding(app: tauri::AppHandle, post_boot: String, close_action: String) {
    use tauri::Manager;
    let exit = close_action == "exit";
    let _ = update_config(|cfg| {
        cfg.onboarded = true;
        cfg.post_boot = if post_boot == "tray" { "tray" } else { "show" }.to_string();
        cfg.close_action = if exit { "exit" } else { "minimize" }.to_string();
    });

    if exit {
        crate::control::begin_quit();
        app.exit(0);
    } else if let Some(w) = app.get_webview_window("control") {
        let _ = w.hide();
    }
}

/// Set (or clear, when `name` is empty/whitespace) a per-app loading-bar label.
#[tauri::command]
pub fn set_startup_name(id: String, name: String) -> Result<(), String> {
    update_config(|cfg| {
        if name.trim().is_empty() {
            cfg.name_overrides.remove(&id);
        } else {
            cfg.name_overrides.insert(id, name.trim().to_string());
        }
    })
}

/// Hide or show an app on the loading bar (it still starts in Windows).
#[tauri::command]
pub fn set_startup_hidden(id: String, hidden: bool) -> Result<(), String> {
    update_config(|cfg| {
        cfg.hidden_apps.retain(|x| x != &id);
        if hidden {
            cfg.hidden_apps.push(id);
        }
    })
}

/// Apply per-app loading-bar overrides: rename via `names`, drop entries whose
/// id is in `hidden`. Pure. Order is preserved.
fn apply_overrides(
    apps: Vec<AppView>,
    names: &HashMap<String, String>,
    hidden: &[String],
) -> Vec<AppView> {
    apps.into_iter()
        .filter(|a| !hidden.iter().any(|h| h == &a.id))
        .map(|mut a| {
            if let Some(n) = names.get(&a.id) {
                a.name = n.clone();
            }
            a
        })
        .collect()
}

/// The behavior + placement subset the Control Center's Behavior panel writes.
/// Deserialized from the frontend; every enum field is normalized on apply.
#[derive(Debug, Clone, serde::Deserialize)]
pub struct BehaviorSettings {
    pub enabled: bool,
    pub confirmation_linger_secs: u64,
    pub compression_mode: String,
    pub post_boot: String,
    pub close_action: String,
    pub bar_anchor: String,
    pub bar_offset_px: u32,
    pub bar_bounds: String,
}

fn norm(value: &str, allowed: &[&str], default: &str) -> String {
    if allowed.contains(&value) { value.to_string() } else { default.to_string() }
}

/// Overwrite only the behavior/placement fields of `cfg` from `s`, normalizing
/// every enum string to a known value (unknown → default). Pure; theme,
/// overrides, name/hidden, and onboarded are untouched.
pub fn apply_behavior_settings(mut cfg: Config, s: BehaviorSettings) -> Config {
    cfg.enabled = s.enabled;
    cfg.confirmation_linger_secs = s.confirmation_linger_secs;
    cfg.compression_mode = norm(
        &s.compression_mode,
        &["current-keeps-name", "truncate-then-hide-all", "always-icon-only"],
        "current-keeps-name",
    );
    cfg.post_boot = norm(&s.post_boot, &["show", "tray"], "show");
    cfg.close_action = norm(&s.close_action, &["minimize", "exit"], "minimize");
    cfg.bar_anchor = norm(&s.bar_anchor, &["top", "bottom"], "top");
    cfg.bar_offset_px = s.bar_offset_px;
    cfg.bar_bounds = norm(&s.bar_bounds, &["work-area", "full-monitor"], "work-area");
    cfg
}

/// Persist the behavior + placement settings (load → apply → save). Leaves
/// theme/customization/manager fields intact. Autostart (`run_at_login`) is NOT
/// handled here — it flows through `set_autostart` so there is a single code
/// path that registers/unregisters.
#[tauri::command]
pub fn set_behavior_settings(settings: BehaviorSettings) -> Result<(), String> {
    update_config(|cfg| *cfg = apply_behavior_settings(std::mem::take(cfg), settings))
}

/// Live autostart status for the Behavior panel: the persisted intent plus the
/// real registration level ("early" | "late" | "off").
#[derive(Debug, Clone, serde::Serialize)]
pub struct AutostartStatus {
    pub run_at_login: bool,
    pub kind: String,
}

#[tauri::command(async)]
pub fn get_autostart_status() -> AutostartStatus {
    AutostartStatus {
        run_at_login: Config::load().run_at_login,
        kind: crate::launch::status().kind().to_string(),
    }
}

/// Turn "Start with Windows" on or off. Persists `run_at_login`, lays down (or
/// removes) the Run-key baseline via `sync`, then triggers the one elevated
/// helper that creates/deletes the onlogon task. Returns once the user has
/// answered the UAC prompt, so the UI starts checking for the result only then.
#[tauri::command(async)]
pub fn set_autostart(enable: bool) -> Result<(), String> {
    update_config(|cfg| cfg.run_at_login = enable)?;
    crate::launch::sync(enable);
    if enable {
        crate::launch::clear_run_key_disabled();
        let _ = crate::launch::relaunch_elevated("--install-early-launch");
    } else if crate::launch::status().task {
        let _ = crate::launch::relaunch_elevated("--uninstall-early-launch");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_targets_map_to_commands() {
        assert_eq!(
            system_target_argv("startup-apps"),
            Some(("explorer.exe", &["ms-settings:startupapps"][..]))
        );
        assert_eq!(
            system_target_argv("startup-folder"),
            Some(("explorer.exe", &["shell:startup"][..]))
        );
        assert_eq!(
            system_target_argv("power"),
            Some(("explorer.exe", &["ms-settings:powersleep"][..]))
        );
        assert_eq!(
            system_target_argv("power-classic"),
            Some(("control.exe", &["powercfg.cpl"][..]))
        );
    }

    #[test]
    fn unknown_target_is_none() {
        assert_eq!(system_target_argv("nope"), None);
    }

    #[test]
    fn apply_overrides_renames_and_hides() {
        let apps = vec![
            AppView { id: "id1".into(), name: "Detected One".into(), provisional: false },
            AppView { id: "id2".into(), name: "Two".into(), provisional: false },
        ];
        let mut names = HashMap::new();
        names.insert("id1".to_string(), "Clean Name".to_string());
        let hidden = vec!["id2".to_string()];
        let out = apply_overrides(apps, &names, &hidden);
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].id, "id1");
        assert_eq!(out[0].name, "Clean Name");
    }

    #[test]
    fn overlay_rect_top_work_area_pins_to_work_top() {
        // Monitor 1920x1080 at origin; taskbar 40px tall at the bottom → work area 1920x1040.
        let (x, y, w, h) = overlay_rect((0, 0), (1920, 1080), (0, 0), (1920, 1040), Anchor::Top, Bounds::WorkArea, 50, 1.0);
        assert_eq!((x, y, w), (0, 0, 1920)); // pinned to work-area top
        assert_eq!(h, 50 + 140);             // offset + BAND
    }

    #[test]
    fn overlay_rect_bottom_work_area_clears_taskbar() {
        // Bottom anchor in the work area: window's bottom aligns to the work-area
        // bottom (1040), NOT the monitor bottom (1080) — so it sits above the taskbar.
        let (_x, y, _w, h) = overlay_rect((0, 0), (1920, 1080), (0, 0), (1920, 1040), Anchor::Bottom, Bounds::WorkArea, 16, 1.0);
        assert_eq!(h, 16 + 140);
        assert_eq!(y, 1040 - (16 + 140) as i32); // bottom edge == 1040 (work-area bottom)
    }

    #[test]
    fn overlay_rect_bottom_full_monitor_uses_screen_edge() {
        let (_x, y, _w, h) = overlay_rect((0, 0), (1920, 1080), (0, 0), (1920, 1040), Anchor::Bottom, Bounds::FullMonitor, 16, 1.0);
        assert_eq!(y, 1080 - h as i32); // bottom edge == 1080 (monitor bottom)
    }

    #[test]
    fn overlay_rect_fits_the_bar_on_a_scaled_display() {
        // At 200% the page's 50px offset + 68px bar are 236 physical px.
        let (_x, y, _w, h) = overlay_rect((0, 0), (3840, 2160), (0, 0), (3840, 2080), Anchor::Bottom, Bounds::WorkArea, 50, 2.0);
        assert!(h >= 236, "bar clipped: window is only {h}px tall");
        assert_eq!(y + h as i32, 2080);
    }

    #[test]
    fn monitor_state_replays_what_a_late_page_missed() {
        let state = MonitorState::default();
        state.record(&MonitorEvent::AppLaunched { id: "a".into() });
        state.record(&MonitorEvent::Progress { done: 1, total: 1 });
        let ready = MonitorEvent::Ready { elapsed_secs: 3, usual_secs: None };
        state.record(&ready);
        let snapshot = state.0.lock().unwrap().clone();
        assert_eq!(snapshot.launched, vec!["a".to_string()]);
        assert_eq!(snapshot.ready, Some(ready));
    }

    #[test]
    fn parse_anchor_and_bounds_fall_back_to_defaults() {
        assert_eq!(parse_anchor("bottom"), Anchor::Bottom);
        assert_eq!(parse_anchor("nonsense"), Anchor::Top);
        assert_eq!(parse_bounds("full-monitor"), Bounds::FullMonitor);
        assert_eq!(parse_bounds("nonsense"), Bounds::WorkArea);
    }

    #[test]
    fn apply_behavior_settings_sets_fields_and_normalizes_enums() {
        let cfg = Config::default();
        let s = BehaviorSettings {
            enabled: false,
            confirmation_linger_secs: 9,
            compression_mode: "always-icon-only".into(),
            post_boot: "tray".into(),
            close_action: "exit".into(),
            bar_anchor: "bottom".into(),
            bar_offset_px: 24,
            bar_bounds: "full-monitor".into(),
        };
        let out = apply_behavior_settings(cfg, s);
        assert_eq!(out.enabled, false);
        assert_eq!(out.confirmation_linger_secs, 9);
        assert_eq!(out.compression_mode, "always-icon-only");
        assert_eq!(out.post_boot, "tray");
        assert_eq!(out.close_action, "exit");
        assert_eq!(out.bar_anchor, "bottom");
        assert_eq!(out.bar_offset_px, 24);
        assert_eq!(out.bar_bounds, "full-monitor");
    }

    #[test]
    fn apply_behavior_settings_rejects_unknown_enum_values() {
        let s = BehaviorSettings {
            enabled: true,
            confirmation_linger_secs: 5,
            compression_mode: "bogus".into(),
            post_boot: "bogus".into(),
            close_action: "bogus".into(),
            bar_anchor: "bogus".into(),
            bar_offset_px: 50,
            bar_bounds: "bogus".into(),
        };
        let out = apply_behavior_settings(Config::default(), s);
        // Unknown enum strings fall back to defaults; the bar can never be wedged.
        assert_eq!(out.compression_mode, "current-keeps-name");
        assert_eq!(out.post_boot, "show");
        assert_eq!(out.close_action, "minimize");
        assert_eq!(out.bar_anchor, "top");
        assert_eq!(out.bar_bounds, "work-area");
    }

    #[test]
    fn apply_behavior_settings_preserves_unrelated_fields() {
        let mut cfg = Config::default();
        cfg.theme = "synthwave".into();
        cfg.hidden_apps.push("c:\\a\\x.exe".into());
        let s = BehaviorSettings {
            enabled: true, confirmation_linger_secs: 5,
            compression_mode: "current-keeps-name".into(), post_boot: "show".into(),
            close_action: "minimize".into(), bar_anchor: "top".into(),
            bar_offset_px: 50, bar_bounds: "work-area".into(),
        };
        let out = apply_behavior_settings(cfg, s);
        assert_eq!(out.theme, "synthwave");
        assert_eq!(out.hidden_apps, vec!["c:\\a\\x.exe".to_string()]);
    }

    #[test]
    fn norm_sort_accepts_known_and_defaults_unknown() {
        assert_eq!(norm_sort("time"), "time");
        assert_eq!(norm_sort("impact"), "impact");
        assert_eq!(norm_sort("name"), "name");
        assert_eq!(norm_sort("bogus"), "name");
    }

    #[test]
    fn collect_icon_items_joins_ids_to_paths() {
        let mut map = HashMap::new();
        map.insert("id1".to_string(), r"c:\a\one.exe".to_string());
        map.insert("id2".to_string(), r"c:\b\two.exe".to_string());
        let items = collect_icon_items(vec!["id2".into(), "missing".into()], &map);
        // Only known ids map through; unknown ids are dropped.
        assert_eq!(items, vec![("id2".to_string(), r"c:\b\two.exe".to_string())]);
    }
}
