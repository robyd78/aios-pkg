//! Hub routing concepts.
//!
//! The current tab switching behavior still lives in `src/ui.rs`, but the
//! ownership of top-level destinations now lives here.

/// Top-level Hub destinations already visible in the current product.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TopTab {
    Install,
    Apps,
    Repos,
    Updates,
    Ppas,
}

impl TopTab {
    pub fn next(self) -> Self {
        match self {
            Self::Install => Self::Apps,
            Self::Apps => Self::Repos,
            Self::Repos => Self::Updates,
            Self::Updates => Self::Ppas,
            Self::Ppas => Self::Install,
        }
    }

    pub fn prev(self) -> Self {
        match self {
            Self::Install => Self::Ppas,
            Self::Apps => Self::Install,
            Self::Repos => Self::Apps,
            Self::Updates => Self::Repos,
            Self::Ppas => Self::Updates,
        }
    }
}
