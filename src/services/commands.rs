use std::{
    io::{self, Write},
    process::{Command, Stdio},
    sync::mpsc::Sender,
    thread,
};

use std::io::Read;

#[derive(Debug)]
pub enum CommandEvent {
    Line(String),
    Done(i32),
}

pub fn run_sudo_command_with_password(
    args: &[&str],
    password: &str,
    label: &str,
    stdin_null_after_password: bool,
) -> io::Result<(i32, String)> {
    let mut cmd = Command::new("sudo");
    cmd.arg("-S").arg("--");
    for a in args {
        cmd.arg(a);
    }
    cmd.stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    crate::app::append_debug_log(&format!(
        "[sudo-spawn] label=\"{}\" stdin=piped stdout=piped stderr=piped stdin_null_after_password={}",
        label, stdin_null_after_password
    ));
    let mut child = cmd.spawn()?;
    crate::app::append_debug_log(&format!("[sudo-spawned] label=\"{}\"", label));

    if let Some(mut stdin) = child.stdin.take() {
        stdin.write_all(password.as_bytes())?;
        stdin.write_all(b"\n")?;
        if !stdin_null_after_password {
            child.stdin = Some(stdin);
        }
    }

    let output = child.wait_with_output()?;
    crate::app::append_debug_log(&format!(
        "[sudo-exit] label=\"{}\" code={:?}",
        label,
        output.status.code()
    ));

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

pub fn run_command_stream(
    cmd: &str,
    args: &[String],
    label: &str,
    tx: &Sender<CommandEvent>,
) -> io::Result<i32> {
    let mut child = Command::new(cmd)
        .args(args)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;

    let tx_out = tx.clone();
    let tx_err = tx.clone();
    let mut stdout_handle = None;
    if let Some(stdout) = child.stdout.take() {
        stdout_handle = Some(thread::spawn(move || {
            stream_reader(stdout, &tx_out);
        }));
    }

    let mut stderr_handle = None;
    if let Some(stderr) = child.stderr.take() {
        stderr_handle = Some(thread::spawn(move || {
            stream_reader(stderr, &tx_err);
        }));
    }

    let status = child.wait()?;

    if let Some(h) = stdout_handle {
        let _ = h.join();
    }
    if let Some(h) = stderr_handle {
        let _ = h.join();
    }

    let code = status.code().unwrap_or(-1);
    let _ = tx.send(CommandEvent::Line(format!("[exit code: {code}]\n\n")));
    crate::app::append_debug_log(&format!(
        "[cmd-exit] label=\"{}\" code={:?}",
        label,
        status.code()
    ));
    Ok(code)
}

pub fn run_sudo_command_stream(
    args: &[String],
    password: &str,
    label: &str,
    stdin_null_after_password: bool,
    tx: &Sender<CommandEvent>,
) -> io::Result<i32> {
    let mut cmd = Command::new("sudo");
    cmd.arg("-S").arg("--");
    for a in args {
        cmd.arg(a);
    }
    cmd.stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    crate::app::append_debug_log(&format!(
        "[sudo-spawn] label=\"{}\" stdin=piped stdout=piped stderr=piped stdin_null_after_password={}",
        label, stdin_null_after_password
    ));
    let mut child = cmd.spawn()?;
    crate::app::append_debug_log(&format!("[sudo-spawned] label=\"{}\"", label));

    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(password.as_bytes());
        let _ = stdin.write_all(b"\n");
        if !stdin_null_after_password {
            child.stdin = Some(stdin);
        }
    }

    let tx_out = tx.clone();
    let tx_err = tx.clone();
    let mut stdout_handle = None;
    if let Some(stdout) = child.stdout.take() {
        stdout_handle = Some(thread::spawn(move || {
            stream_reader(stdout, &tx_out);
        }));
    }

    let mut stderr_handle = None;
    if let Some(stderr) = child.stderr.take() {
        stderr_handle = Some(thread::spawn(move || {
            stream_reader(stderr, &tx_err);
        }));
    }

    let status = child.wait()?;

    if let Some(h) = stdout_handle {
        let _ = h.join();
    }
    if let Some(h) = stderr_handle {
        let _ = h.join();
    }

    let code = status.code().unwrap_or(-1);
    let _ = tx.send(CommandEvent::Line(format!("[exit code: {code}]\n\n")));
    crate::app::append_debug_log(&format!(
        "[sudo-exit] label=\"{}\" code={:?}",
        label,
        status.code()
    ));
    Ok(code)
}

fn stream_reader<R: Read + Send + 'static>(mut reader: R, tx: &Sender<CommandEvent>) {
    let mut buf = [0u8; 1024];
    loop {
        match reader.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => {
                let text = String::from_utf8_lossy(&buf[..n]).to_string();
                let _ = tx.send(CommandEvent::Line(text));
            }
            Err(_) => break,
        }
    }
}
