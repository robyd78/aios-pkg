//! Repos-owned state concepts.

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RepoAction {
    Add(String),
    Remove(String),
}

#[derive(Debug, Clone, Default)]
pub struct ReposState {
    pub in_progress: bool,
    pub pending: Option<RepoAction>,
    pub list_index: usize,
    pub list_scroll: usize,
    pub list_items: Vec<RepoListItem>,
    pub list_cache_valid: bool,
    pub input: String,
    pub error: Option<String>,
    pub pending_remove: Option<String>,
    pub pending_remove_impact: Option<RepoRemoveImpact>,
    pub pending_review: Option<String>,
    pub focus_source: Option<String>,
}

#[derive(Debug, Clone)]
pub struct RepoListItem {
    pub source_value: String,
    pub enabled: bool,
    pub is_system: bool,
    pub installed_count: Option<usize>,
}

#[derive(Debug, Clone, Default)]
pub struct RepoRemoveImpact {
    pub provenance_names: Vec<String>,
    pub repairable: Vec<String>,
    pub risky: Vec<String>,
    pub unknown: Vec<String>,
}
