use serde::Serialize;

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum MonitorEvent {
    AppLaunched { id: String },
    Progress { done: usize, total: usize },
    /// `usual_secs` is the typical time over recent startups, once known.
    Ready { elapsed_secs: u64, usual_secs: Option<u32> },
}
