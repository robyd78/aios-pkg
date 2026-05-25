//! Intent vocabulary and candidate ranking for App Shortcuts / Intent Launcher.
//!
//! Intents are stable user-facing roles. Apps are replaceable, and bindings
//! remain a separate concern from intent resolution.

use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum AppIntentId {
    Browser,
    Files,
    Terminal,
    Music,
    AiAssistant,
}

impl AppIntentId {
    pub fn stable_id(self) -> &'static str {
        match self {
            Self::Browser => "browser",
            Self::Files => "files",
            Self::Terminal => "terminal",
            Self::Music => "music",
            Self::AiAssistant => "ai_assistant",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AppIntentDefinition {
    pub id: AppIntentId,
    pub stable_id: &'static str,
    pub label: &'static str,
    pub description: &'static str,
    pub default_shortcut: &'static str,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IntentCandidateSource {
    SystemPackage,
    UnknownExternal,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct IntentCandidateMatch {
    pub score: u16,
    pub reason: &'static str,
}

impl IntentCandidateMatch {
    pub fn confidence_label(self) -> &'static str {
        match self.score {
            95..=u16::MAX => "strong",
            75..=94 => "good",
            55..=74 => "possible",
            _ => "broad",
        }
    }
}

pub const APP_INTENTS: [AppIntentDefinition; 5] = [
    AppIntentDefinition {
        id: AppIntentId::Browser,
        stable_id: "browser",
        label: "Browser",
        description: "Open websites and web apps",
        default_shortcut: "Super+B",
    },
    AppIntentDefinition {
        id: AppIntentId::Files,
        stable_id: "files",
        label: "Files",
        description: "Browse folders and documents",
        default_shortcut: "Super+F",
    },
    AppIntentDefinition {
        id: AppIntentId::Terminal,
        stable_id: "terminal",
        label: "Terminal",
        description: "Open a shell for commands and scripts",
        default_shortcut: "Super+T",
    },
    AppIntentDefinition {
        id: AppIntentId::Music,
        stable_id: "music",
        label: "Music",
        description: "Play music and audio apps",
        default_shortcut: "Super+M",
    },
    AppIntentDefinition {
        id: AppIntentId::AiAssistant,
        stable_id: "ai_assistant",
        label: "AI Assistant",
        description: "Open the primary AI helper",
        default_shortcut: "Super+A",
    },
];

pub fn intent_definition(stable_id: &str) -> Option<AppIntentDefinition> {
    let normalized = stable_id.replace('-', "_");
    APP_INTENTS
        .iter()
        .copied()
        .find(|intent| intent.stable_id == normalized)
}

pub fn match_intent_candidate(
    intent: AppIntentId,
    app_name: &str,
    exec: Option<&str>,
    desktop_path: &Path,
    source: IntentCandidateSource,
) -> Option<IntentCandidateMatch> {
    let name = app_name.to_lowercase();
    let exec = exec.unwrap_or("").to_lowercase();
    let desktop = desktop_path
        .file_stem()
        .and_then(|stem| stem.to_str())
        .unwrap_or_default()
        .to_lowercase();

    let keywords = intent_keywords(intent);
    let exact_name_match = keywords.iter().any(|keyword| name == *keyword);
    let exact_desktop_match = keywords.iter().any(|keyword| desktop == *keyword);
    let exact_exec_match = keywords.iter().any(|keyword| exec.starts_with(keyword));
    let name_match = keywords.iter().any(|keyword| name.contains(keyword));
    let desktop_match = keywords.iter().any(|keyword| desktop.contains(keyword));
    let exec_match = keywords.iter().any(|keyword| exec.contains(keyword));

    let (mut score, reason) = if exact_desktop_match || desktop_match {
        (90u16, "desktop filename match")
    } else if exact_exec_match || exec_match {
        (82u16, "command match")
    } else if exact_name_match || name_match {
        (76u16, "display name match")
    } else {
        return None;
    };

    if source == IntentCandidateSource::SystemPackage {
        score += 5;
    }

    Some(IntentCandidateMatch { score, reason })
}

fn intent_keywords(intent: AppIntentId) -> &'static [&'static str] {
    match intent {
        AppIntentId::Browser => &[
            "browser",
            "brave",
            "firefox",
            "chrome",
            "chromium",
            "vivaldi",
            "librewolf",
        ],
        AppIntentId::Files => &[
            "files",
            "nautilus",
            "thunar",
            "dolphin",
            "pcmanfm",
            "nemo",
            "doublecmd",
        ],
        AppIntentId::Terminal => &[
            "ghostty",
            "terminal",
            "kitty",
            "wezterm",
            "alacritty",
            "konsole",
            "xterm",
            "foot",
            "tilix",
        ],
        AppIntentId::Music => &[
            "spotify",
            "music",
            "rhythmbox",
            "lollypop",
            "amberol",
            "clementine",
            "vlc",
        ],
        AppIntentId::AiAssistant => &[
            "assistant",
            "chatgpt",
            "claude",
            "ollama",
            "openwebui",
            "aios",
            "copilot",
        ],
    }
}
