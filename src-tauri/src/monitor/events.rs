use serde::Serialize;

/// Events emitted as startup progresses. `Serialize` so 1C can forward them
/// over Tauri's event channel unchanged.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum MonitorEvent {
    /// An expected app's process was observed (id = ExpectedApp.id).
    AppLaunched { id: String },
    /// Aggregate progress.
    Progress { done: usize, total: usize },
    /// A settle sample (for live UI feedback before "ready").
    Settling { cpu: f32, disk_bps: u64 },
    /// System has settled; startup considered ready. NOTE: the `done` from the
    /// last `Progress` may be < `total` here — readiness is driven by the
    /// system-settle signal, not by every expected app being observed. The UI
    /// must not assume `done == total` when this arrives.
    Ready { elapsed_secs: u64 },
}
