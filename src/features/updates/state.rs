//! Updates-owned state concepts.

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UpdateAction {
    Check,
    UpgradeAll,
    UpgradeOne(String),
}

#[derive(Debug, Clone, Default)]
pub struct UpdatesState {
    pub in_progress: bool,
    pub action: Option<UpdateAction>,
    pub checked: bool,
    pub available: bool,
    pub packages: Vec<String>,
    pub list_index: usize,
    pub list_scroll: usize,
    pub quiet: bool,
    pub quiet_log: String,
    pub last_error: Option<String>,
    pub refresh_pending: bool,
}
