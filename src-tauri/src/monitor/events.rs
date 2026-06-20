use serde::Serialize;

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum MonitorEvent {
    AppLaunched { id: String },
    Progress { done: usize, total: usize },
    Ready { elapsed_secs: u64 },
}
