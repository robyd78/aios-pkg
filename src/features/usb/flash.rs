use std::{
    path::{Path, PathBuf},
    process::Command,
    sync::{Arc, Mutex},
    thread,
};

#[derive(Debug, Clone)]
pub struct FlashResult {
    pub done: bool,
    pub ok: bool,
    pub summary: String,
}

pub fn start_flash_job(iso_path: PathBuf, device_name: String) -> Arc<Mutex<FlashResult>> {
    let shared = Arc::new(Mutex::new(FlashResult {
        done: false,
        ok: false,
        summary: String::new(),
    }));
    let state = shared.clone();

    thread::spawn(move || {
        let (ok, summary) = match flash_iso_to_device(&iso_path, &device_name) {
            Ok(()) => {
                let mut summary = format!("{} -> /dev/{}", iso_path.display(), device_name);
                match safe_eject_device(&device_name) {
                    Ok(()) => {
                        summary.push_str("\nDevice powered off; it should now be safe to unplug.");
                    }
                    Err(err) => {
                        summary.push_str(&format!(
                            "\nNote: could not fully prepare for eject: {}",
                            err
                        ));
                    }
                }
                (true, summary)
            }
            Err(err) => (false, err),
        };

        notify_flash_result(ok, &summary);

        if let Ok(mut result) = state.lock() {
            result.done = true;
            result.ok = ok;
            result.summary = summary;
        }
    });

    shared
}

fn flash_iso_to_device(iso_path: &Path, device_name: &str) -> Result<(), String> {
    if !iso_path.exists() {
        return Err(format!("ISO file not found: {}", iso_path.display()));
    }

    let dev_path = format!("/dev/{device_name}");
    let output = Command::new("dd")
        .arg(format!("if={}", iso_path.display()))
        .arg(format!("of={dev_path}"))
        .arg("bs=4M")
        .arg("conv=fsync")
        .output()
        .map_err(|e| format!("Failed to start dd: {e}"))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(format!(
            "dd exited with status {}: {}",
            output.status,
            stderr.trim()
        ));
    }

    Ok(())
}

fn safe_eject_device(device_name: &str) -> Result<(), String> {
    let dev_path = format!("/dev/{device_name}");
    let _ = Command::new("sync").status();
    let status = Command::new("udisksctl")
        .arg("power-off")
        .arg("-b")
        .arg(&dev_path)
        .status();

    match status {
        Ok(s) if s.success() => Ok(()),
        Ok(s) => Err(format!("udisksctl power-off failed: {s}")),
        Err(e) => Err(format!("Failed to run udisksctl: {e}")),
    }
}

fn notify_flash_result(ok: bool, summary: &str) {
    let title = if ok {
        "AIOS-USB: Flash complete"
    } else {
        "AIOS-USB: Flash FAILED"
    };
    let icon = if ok {
        "dialog-information"
    } else {
        "dialog-error"
    };

    let _ = Command::new("notify-send")
        .arg("-i")
        .arg(icon)
        .arg(title)
        .arg(summary)
        .status();
}
