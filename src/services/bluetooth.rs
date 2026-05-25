use std::{collections::HashMap, error::Error, fmt, process::Command, sync::mpsc::Sender, thread};

use crate::{
    app::append_debug_log,
    hub::events::{AppEvent, SettingsEvent},
};
use serde_json::Value;
use zbus::{blocking::Connection, message::Type, MatchRule};

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct BluetoothState {
    pub service_available: bool,
    pub adapter: Option<BluetoothAdapter>,
    pub nearby_devices: Vec<BluetoothDevice>,
    pub paired_devices: Vec<BluetoothDevice>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BluetoothAdapter {
    pub object_path: String,
    pub address: Option<String>,
    pub name: Option<String>,
    pub alias: Option<String>,
    pub powered: bool,
    pub discovering: bool,
    pub discoverable: bool,
    pub pairable: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BluetoothDevice {
    pub object_path: String,
    pub address: String,
    pub name: Option<String>,
    pub alias: Option<String>,
    pub icon: Option<String>,
    pub paired: bool,
    pub trusted: bool,
    pub connected: bool,
    pub discovered: bool,
    pub rssi: Option<i16>,
    pub services_resolved: bool,
    pub service_uuids: Vec<String>,
}

#[derive(Debug)]
pub enum BluetoothServiceError {
    CommandFailed {
        command: &'static str,
        stderr: String,
    },
    Unavailable {
        context: &'static str,
        details: String,
    },
    Parse {
        context: &'static str,
        details: String,
    },
}

impl fmt::Display for BluetoothServiceError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::CommandFailed { command, stderr } => {
                write!(f, "{command} failed: {}", stderr.trim())
            }
            Self::Unavailable { context, details } => write!(f, "{context}: {details}"),
            Self::Parse { context, details } => write!(f, "{context} parse failed: {details}"),
        }
    }
}

impl Error for BluetoothServiceError {}

#[derive(Debug, Default, Clone, Copy)]
pub struct BluetoothService;

impl BluetoothService {
    pub fn new() -> Self {
        Self
    }

    pub fn spawn_bluez_change_watcher(
        tx: Sender<AppEvent>,
    ) -> zbus::Result<thread::JoinHandle<()>> {
        let connection = Connection::system()?;
        append_debug_log("[bluetooth-watch] system bus connected");
        Ok(thread::spawn(move || {
            append_debug_log("[bluetooth-watch] watcher thread entered");
            if let Err(err) = watch_bluez_changes(connection, tx) {
                append_debug_log(&format!("[bluetooth-watch] watcher error: {err}"));
            }
            append_debug_log("[bluetooth-watch] watcher loop exited");
        }))
    }

    pub fn read_state(&self) -> Result<BluetoothState, BluetoothServiceError> {
        let Some(json) = read_bluez_managed_objects()? else {
            return Ok(BluetoothState::default());
        };

        parse_bluetooth_state(&json)
    }

    pub fn set_adapter_powered(&self, powered: bool) -> Result<(), BluetoothServiceError> {
        let state = self.read_state()?;
        let adapter = state
            .adapter
            .ok_or_else(|| BluetoothServiceError::Unavailable {
                context: "bluetooth adapter",
                details: "no Bluetooth adapter is available".to_string(),
            })?;

        run_busctl(
            &[
                "set-property",
                "org.bluez",
                adapter.object_path.as_str(),
                "org.bluez.Adapter1",
                "Powered",
                "b",
                if powered { "true" } else { "false" },
            ],
            "busctl",
        )
    }

    pub fn start_discovery(&self) -> Result<(), BluetoothServiceError> {
        let state = self.read_state()?;
        let adapter = state
            .adapter
            .ok_or_else(|| BluetoothServiceError::Unavailable {
                context: "bluetooth adapter",
                details: "no Bluetooth adapter is available".to_string(),
            })?;

        run_busctl(
            &[
                "call",
                "org.bluez",
                adapter.object_path.as_str(),
                "org.bluez.Adapter1",
                "StartDiscovery",
            ],
            "busctl",
        )
    }

    pub fn set_adapter_discoverable(
        &self,
        discoverable: bool,
    ) -> Result<(), BluetoothServiceError> {
        let state = self.read_state()?;
        let adapter = state
            .adapter
            .ok_or_else(|| BluetoothServiceError::Unavailable {
                context: "bluetooth adapter",
                details: "no Bluetooth adapter is available".to_string(),
            })?;

        run_busctl(
            &[
                "set-property",
                "org.bluez",
                adapter.object_path.as_str(),
                "org.bluez.Adapter1",
                "Discoverable",
                "b",
                if discoverable { "true" } else { "false" },
            ],
            "busctl",
        )
    }

    pub fn set_adapter_pairable(&self, pairable: bool) -> Result<(), BluetoothServiceError> {
        let state = self.read_state()?;
        let adapter = state
            .adapter
            .ok_or_else(|| BluetoothServiceError::Unavailable {
                context: "bluetooth adapter",
                details: "no Bluetooth adapter is available".to_string(),
            })?;

        run_busctl(
            &[
                "set-property",
                "org.bluez",
                adapter.object_path.as_str(),
                "org.bluez.Adapter1",
                "Pairable",
                "b",
                if pairable { "true" } else { "false" },
            ],
            "busctl",
        )
    }

    pub fn stop_discovery(&self) -> Result<(), BluetoothServiceError> {
        let state = self.read_state()?;
        let adapter = state
            .adapter
            .ok_or_else(|| BluetoothServiceError::Unavailable {
                context: "bluetooth adapter",
                details: "no Bluetooth adapter is available".to_string(),
            })?;

        run_busctl(
            &[
                "call",
                "org.bluez",
                adapter.object_path.as_str(),
                "org.bluez.Adapter1",
                "StopDiscovery",
            ],
            "busctl",
        )
    }

    pub fn connect_device(&self, device_path: &str) -> Result<(), BluetoothServiceError> {
        run_busctl(
            &[
                "call",
                "org.bluez",
                device_path,
                "org.bluez.Device1",
                "Connect",
            ],
            "busctl",
        )
    }

    pub fn pair_device(&self, device_path: &str) -> Result<(), BluetoothServiceError> {
        run_busctl(
            &[
                "call",
                "org.bluez",
                device_path,
                "org.bluez.Device1",
                "Pair",
            ],
            "busctl",
        )
    }

    pub fn disconnect_device(&self, device_path: &str) -> Result<(), BluetoothServiceError> {
        run_busctl(
            &[
                "call",
                "org.bluez",
                device_path,
                "org.bluez.Device1",
                "Disconnect",
            ],
            "busctl",
        )
    }

    pub fn set_device_trusted(
        &self,
        device_path: &str,
        trusted: bool,
    ) -> Result<(), BluetoothServiceError> {
        run_busctl(
            &[
                "set-property",
                "org.bluez",
                device_path,
                "org.bluez.Device1",
                "Trusted",
                "b",
                if trusted { "true" } else { "false" },
            ],
            "busctl",
        )
    }
}

fn watch_bluez_changes(connection: Connection, tx: Sender<AppEvent>) -> zbus::Result<()> {
    let rule = MatchRule::builder()
        .msg_type(Type::Signal)
        .path_namespace("/org/bluez")?
        .build();
    let mut messages =
        zbus::blocking::MessageIterator::for_match_rule(rule, &connection, Some(64))?;
    append_debug_log("[bluetooth-watch] BlueZ path match rule installed");

    for message in &mut messages {
        let Ok(message) = message else {
            append_debug_log("[bluetooth-watch] message read error");
            continue;
        };
        let header = message.header();
        let Some(path) = header.path() else {
            continue;
        };
        let interface = header.interface().map(|interface| interface.as_str());
        let member = header.member().map(|member| member.as_str());
        if !is_bluez_candidate_signal(interface, member) {
            continue;
        }
        let path = path.as_str();
        if !is_bluez_object_path(path) {
            continue;
        }
        if !is_relevant_bluez_signal(&message) {
            continue;
        }
        append_debug_log(&format!(
            "[bluetooth-watch] signal accepted path={} interface={} member={}",
            redacted_bluez_path(path),
            interface.unwrap_or("unknown"),
            member.unwrap_or("unknown")
        ));
        if tx
            .send(AppEvent::Settings(SettingsEvent::BluetoothChanged))
            .is_err()
        {
            append_debug_log("[bluetooth-watch] send BluetoothChanged failed");
            break;
        }
        append_debug_log("[bluetooth-watch] sent BluetoothChanged");
    }

    Ok(())
}

fn is_bluez_candidate_signal(interface: Option<&str>, member: Option<&str>) -> bool {
    matches!(
        (interface, member),
        (
            Some("org.freedesktop.DBus.ObjectManager"),
            Some("InterfacesAdded" | "InterfacesRemoved")
        ) | (
            Some("org.freedesktop.DBus.Properties"),
            Some("PropertiesChanged")
        )
    )
}

fn is_bluez_object_path(path: &str) -> bool {
    path == "/org/bluez" || path.starts_with("/org/bluez/")
}

fn redacted_bluez_path(path: &str) -> String {
    if let Some((prefix, _)) = path.split_once("/dev_") {
        format!("{prefix}/dev_<redacted>")
    } else {
        path.to_string()
    }
}

fn is_relevant_bluez_signal(message: &zbus::Message) -> bool {
    let header = message.header();
    let interface = header.interface().map(|interface| interface.as_str());
    let member = header.member().map(|member| member.as_str());

    match (interface, member) {
        (
            Some("org.freedesktop.DBus.ObjectManager"),
            Some("InterfacesAdded" | "InterfacesRemoved"),
        ) => true,
        (Some("org.freedesktop.DBus.Properties"), Some("PropertiesChanged")) => message
            .body()
            .deserialize::<(
                String,
                HashMap<String, zbus::zvariant::OwnedValue>,
                Vec<String>,
            )>()
            .map(|(changed_interface, _, _)| {
                matches!(
                    changed_interface.as_str(),
                    "org.bluez.Adapter1" | "org.bluez.Device1"
                )
            })
            .unwrap_or(false),
        _ => false,
    }
}

fn read_bluez_managed_objects() -> Result<Option<Value>, BluetoothServiceError> {
    let output = Command::new("busctl")
        .args([
            "--system",
            "--json=short",
            "call",
            "org.bluez",
            "/",
            "org.freedesktop.DBus.ObjectManager",
            "GetManagedObjects",
        ])
        .output()
        .map_err(|err| BluetoothServiceError::CommandFailed {
            command: "busctl",
            stderr: err.to_string(),
        })?;

    if output.status.success() {
        let stdout = String::from_utf8_lossy(&output.stdout).to_string();
        let value =
            serde_json::from_str::<Value>(&stdout).map_err(|err| BluetoothServiceError::Parse {
                context: "org.bluez GetManagedObjects",
                details: err.to_string(),
            })?;
        Ok(Some(value))
    } else {
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
        if stderr.contains("The name org.bluez was not provided")
            || stderr.contains("org.bluez") && stderr.contains("not provided by any .service files")
        {
            Ok(None)
        } else {
            Err(BluetoothServiceError::CommandFailed {
                command: "busctl",
                stderr,
            })
        }
    }
}

fn parse_bluetooth_state(root: &Value) -> Result<BluetoothState, BluetoothServiceError> {
    let objects = root
        .get("data")
        .and_then(Value::as_array)
        .and_then(|entries| entries.first())
        .and_then(Value::as_object)
        .ok_or_else(|| BluetoothServiceError::Parse {
            context: "org.bluez GetManagedObjects",
            details: "missing object map".to_string(),
        })?;

    let mut adapter = None;
    let mut nearby_devices = Vec::new();
    let mut paired_devices = Vec::new();

    for (path, object_entry) in objects {
        let Some(interfaces) = object_entry.as_object() else {
            continue;
        };

        if let Some(adapter_entry) = interfaces.get("org.bluez.Adapter1") {
            adapter = Some(parse_adapter(path, adapter_entry)?);
        }

        if let Some(device_entry) = interfaces.get("org.bluez.Device1") {
            let device = parse_device(path, device_entry)?;
            if device.discovered {
                nearby_devices.push(device.clone());
            }
            if device.paired {
                paired_devices.push(device.clone());
            }
        }
    }

    nearby_devices.sort_by_key(device_sort_key);
    paired_devices.sort_by_key(device_sort_key);

    Ok(BluetoothState {
        service_available: true,
        adapter,
        nearby_devices,
        paired_devices,
    })
}

fn parse_adapter(path: &str, entry: &Value) -> Result<BluetoothAdapter, BluetoothServiceError> {
    Ok(BluetoothAdapter {
        object_path: path.to_string(),
        address: property_string(entry, "Address"),
        name: property_string(entry, "Name"),
        alias: property_string(entry, "Alias"),
        powered: property_bool(entry, "Powered").unwrap_or(false),
        discovering: property_bool(entry, "Discovering").unwrap_or(false),
        discoverable: property_bool(entry, "Discoverable").unwrap_or(false),
        pairable: property_bool(entry, "Pairable").unwrap_or(false),
    })
}

fn parse_device(path: &str, entry: &Value) -> Result<BluetoothDevice, BluetoothServiceError> {
    let address =
        property_string(entry, "Address").ok_or_else(|| BluetoothServiceError::Parse {
            context: "org.bluez.Device1",
            details: format!("missing Address on {path}"),
        })?;

    let paired = property_bool(entry, "Paired").unwrap_or(false);
    let trusted = property_bool(entry, "Trusted").unwrap_or(false);
    let connected = property_bool(entry, "Connected").unwrap_or(false);
    let rssi = property_i16(entry, "RSSI");
    let services_resolved = property_bool(entry, "ServicesResolved").unwrap_or(false);
    let service_uuids = property_string_list(entry, "UUIDs");
    let name = property_string(entry, "Name");
    let alias = property_string(entry, "Alias");
    let icon = property_string(entry, "Icon");
    let discovered = rssi.is_some()
        || connected
        || services_resolved
        || !service_uuids.is_empty()
        || name.is_some()
        || alias.is_some()
        || icon.is_some()
        || property_entry(entry, "ManufacturerData").is_some()
        || property_entry(entry, "ServiceData").is_some()
        || property_i16(entry, "TxPower").is_some();

    Ok(BluetoothDevice {
        object_path: path.to_string(),
        address,
        name,
        alias,
        icon,
        paired,
        trusted,
        connected,
        discovered,
        rssi,
        services_resolved,
        service_uuids,
    })
}

fn property_entry<'a>(entry: &'a Value, property_name: &str) -> Option<&'a Value> {
    entry.as_object()?.get(property_name)
}

fn property_string(entry: &Value, property_name: &str) -> Option<String> {
    property_entry(entry, property_name)?
        .get("data")?
        .as_str()
        .map(ToString::to_string)
}

fn property_bool(entry: &Value, property_name: &str) -> Option<bool> {
    property_entry(entry, property_name)?.get("data")?.as_bool()
}

fn property_i16(entry: &Value, property_name: &str) -> Option<i16> {
    let data = property_entry(entry, property_name)?.get("data")?;
    if let Some(value) = data.as_i64() {
        i16::try_from(value).ok()
    } else if let Some(value) = data.as_u64() {
        i16::try_from(value).ok()
    } else {
        None
    }
}

fn property_string_list(entry: &Value, property_name: &str) -> Vec<String> {
    property_entry(entry, property_name)
        .and_then(|value| value.get("data"))
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(Value::as_str)
                .map(ToString::to_string)
                .collect::<Vec<_>>()
        })
        .unwrap_or_default()
}

fn run_busctl(args: &[&str], command_name: &'static str) -> Result<(), BluetoothServiceError> {
    let output = Command::new("busctl")
        .arg("--system")
        .args(args)
        .output()
        .map_err(|err| BluetoothServiceError::CommandFailed {
            command: command_name,
            stderr: err.to_string(),
        })?;

    if output.status.success() {
        Ok(())
    } else {
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
        if stderr.contains("The name org.bluez was not provided")
            || stderr.contains("org.bluez") && stderr.contains("not provided by any .service files")
        {
            Err(BluetoothServiceError::Unavailable {
                context: "bluetooth service",
                details: "BlueZ is not available on this machine".to_string(),
            })
        } else {
            Err(BluetoothServiceError::CommandFailed {
                command: command_name,
                stderr,
            })
        }
    }
}

fn device_sort_key(device: &BluetoothDevice) -> (u8, u8, String) {
    (
        if device.connected { 0 } else { 1 },
        if device.paired { 0 } else { 1 },
        device
            .name
            .clone()
            .or_else(|| device.alias.clone())
            .unwrap_or_else(|| device.address.clone()),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_bluez_object_manager_payload() {
        let payload = serde_json::json!({
            "type": "a{oa{sa{sv}}}",
            "data": [{
                "/org/bluez/hci0": {
                    "org.bluez.Adapter1": {
                        "Address": { "type": "s", "data": "AA:BB:CC:DD:EE:FF" },
                        "Name": { "type": "s", "data": "host" },
                        "Alias": { "type": "s", "data": "Host Bluetooth" },
                        "Powered": { "type": "b", "data": true },
                        "Discovering": { "type": "b", "data": true },
                        "Discoverable": { "type": "b", "data": false },
                        "Pairable": { "type": "b", "data": true }
                    }
                },
                "/org/bluez/hci0/dev_AA_BB_CC_DD_EE_01": {
                    "org.bluez.Device1": {
                        "Address": { "type": "s", "data": "AA:BB:CC:DD:EE:01" },
                        "Name": { "type": "s", "data": "Keyboard" },
                        "Paired": { "type": "b", "data": true },
                        "Trusted": { "type": "b", "data": true },
                        "Connected": { "type": "b", "data": false },
                        "RSSI": { "type": "n", "data": -42 }
                    }
                },
                "/org/bluez/hci0/dev_AA_BB_CC_DD_EE_02": {
                    "org.bluez.Device1": {
                        "Address": { "type": "s", "data": "AA:BB:CC:DD:EE:02" },
                        "Name": { "type": "s", "data": "Speaker" },
                        "Paired": { "type": "b", "data": false },
                        "Trusted": { "type": "b", "data": false },
                        "Connected": { "type": "b", "data": false }
                    }
                }
            }]
        });

        let state = parse_bluetooth_state(&payload).expect("Bluetooth state should parse");

        assert!(state.service_available);
        assert_eq!(
            state
                .adapter
                .as_ref()
                .and_then(|adapter| adapter.alias.as_deref()),
            Some("Host Bluetooth")
        );
        assert_eq!(state.paired_devices.len(), 1);
        assert_eq!(state.nearby_devices.len(), 2);
        assert_eq!(state.nearby_devices[0].name.as_deref(), Some("Keyboard"));
        assert_eq!(state.nearby_devices[1].name.as_deref(), Some("Speaker"));
    }
}
