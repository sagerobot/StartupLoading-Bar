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
    /// System has settled; startup considered ready.
    Ready { elapsed_secs: u64 },
}
