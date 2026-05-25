//! Hub and app-level events.
//!
//! This module provides the first small architectural home for shell and
//! service-originated events that the UI and future integrations can share
//! without depending on rendered terminal output.

use crate::hub::{modal::HubModalKind, router::TopTab};

/// Minimal shell events that match current top-level behavior.
///
/// Retained as planned shell event boundary vocabulary for future dispatch.
#[allow(dead_code)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HubEvent {
    RouteChanged(TopTab),
    ModalOpened(HubModalKind),
    ModalClosed,
    SearchStarted,
    NotificationRequested,
}

/// Typed events that can be routed by the app without coupling render code to
/// backend commands or service internals.
#[allow(dead_code)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppEvent {
    Hub(HubEvent),
    Settings(SettingsEvent),
}

/// Settings service events reserved for future live system watchers.
#[allow(dead_code)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingsEvent {
    PowerChanged,
    BluetoothChanged,
    WifiChanged,
    TimeRegionChanged,
    DisplayChanged,
}
