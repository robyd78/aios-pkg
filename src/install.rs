use std::{
    io::{self, Write},
    process::{Command, Stdio},
};

fn run_sudo_command_with_password(
    args: &[&str],
    password: &str,
    label: &str,
) -> io::Result<(i32, String)> {
    let mut cmd = Command::new("sudo");
    cmd.arg("-S").arg("--");
    for a in args {
        cmd.arg(a);
    }
    cmd.stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    let mut child = cmd.spawn()?;

    if let Some(stdin) = child.stdin.as_mut() {
        stdin.write_all(password.as_bytes())?;
        stdin.write_all(b"\n")?;
    }

    let output = child.wait_with_output()?;

    let mut log = String::new();
    log.push_str(&format!("$ {label}\n"));

    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);

    if !stdout.trim().is_empty() {
        log.push_str(&stdout);
        if !stdout.ends_with('\n') {
            log.push('\n');
        }
    }
    if !stderr.trim().is_empty() {
        log.push_str(&stderr);
        if !stderr.ends_with('\n') {
            log.push('\n');
        }
    }

    let code = output.status.code().unwrap_or(-1);
    log.push_str(&format!("[exit code: {code}]\n\n"));

    Ok((code, log))
}

/// Install using `apt-get install -y TARGET` (with sudo + password)
///
/// TARGET can be a package name ("htop") or a local file path ("./foo.deb").
pub fn install_pipeline_with_password(target: &str, password: &str) -> io::Result<(bool, String)> {
    let mut all_logs = String::new();

    let (code, log) = run_sudo_command_with_password(
        &["apt-get", "install", "-y", target],
        password,
        &format!("sudo apt-get install -y {}", target),
    )?;

    all_logs.push_str(&log);

    Ok((code == 0, all_logs))
}
