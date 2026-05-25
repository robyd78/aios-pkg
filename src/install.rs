use std::{
    fs,
    io::{self, Write},
    path::Path,
    process::{Command, Stdio},
    sync::mpsc::{self, Receiver, Sender},
    thread,
};

pub use crate::services::commands::{run_command_stream, run_sudo_command_stream, CommandEvent};

pub fn run_uninstall_plan_stream(
    plan: &crate::model::installed_app::UninstallPlan,
    password: &str,
    tx: &Sender<CommandEvent>,
) -> bool {
    let mut ok = true;
    for step in &plan.steps {
        match step {
            crate::model::installed_app::UninstallAction::RunCommand {
                cmd,
                args,
                needs_sudo,
            } => {
                let label = format!("{} {}", cmd, args.join(" "));
                let _ = tx.send(CommandEvent::Line(format!("$ {label}\n")));
                let result = if *needs_sudo {
                    let mut argv: Vec<String> = Vec::with_capacity(args.len() + 1);
                    argv.push(cmd.clone());
                    for a in args {
                        argv.push(a.clone());
                    }
                    run_sudo_command_stream(&argv, password, &label, true, tx)
                } else {
                    run_command_stream(cmd, args, &label, tx)
                };
                match result {
                    Ok(code) => {
                        if code != 0 {
                            ok = false;
                        }
                    }
                    Err(e) => {
                        let _ = tx.send(CommandEvent::Line(format!(
                            "Uninstall command failed: {e}\n"
                        )));
                        ok = false;
                    }
                }
            }
            crate::model::installed_app::UninstallAction::DeletePath { path } => {
                let target = Path::new(path);
                match fs::metadata(target) {
                    Ok(meta) => {
                        let result = if meta.is_dir() {
                            fs::remove_dir_all(target)
                        } else {
                            fs::remove_file(target)
                        };
                        match result {
                            Ok(_) => {
                                let _ = tx.send(CommandEvent::Line(format!(
                                    "✔ AIOS: Removed path: {}\n",
                                    target.display()
                                )));
                            }
                            Err(e) => {
                                let _ = tx.send(CommandEvent::Line(format!(
                                    "✘ AIOS: Failed to remove {}: {e}\n",
                                    target.display()
                                )));
                                ok = false;
                            }
                        }
                    }
                    Err(e) if e.kind() == io::ErrorKind::NotFound => {
                        let _ = tx.send(CommandEvent::Line(format!(
                            "ℹ AIOS: Path already absent: {}\n",
                            target.display()
                        )));
                    }
                    Err(e) => {
                        let _ = tx.send(CommandEvent::Line(format!(
                            "✘ AIOS: Failed to stat {}: {e}\n",
                            target.display()
                        )));
                        ok = false;
                    }
                }
            }
        }
    }
    ok
}

pub fn spawn_install_with_password(
    target: &str,
    password: &str,
) -> io::Result<Receiver<CommandEvent>> {
    let (tx, rx) = mpsc::channel();
    let target = target.to_string();
    let password = password.to_string();
    thread::spawn(move || {
        let label = format!(
            "sudo env DEBIAN_FRONTEND=noninteractive NEEDRESTART_MODE=a apt-get -o Dpkg::Use-Pty=0 install -y {}",
            target
        );
        let mut cmd = Command::new("sudo");
        cmd.arg("-S")
            .arg("--")
            .arg("env")
            .arg("DEBIAN_FRONTEND=noninteractive")
            .arg("NEEDRESTART_MODE=a")
            .arg("apt-get")
            .arg("-o")
            .arg("Dpkg::Use-Pty=0")
            .arg("install")
            .arg("-y")
            .arg(&target)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());

        let _ = tx.send(CommandEvent::Line(format!("$ {label}\n")));
        crate::app::append_debug_log(&format!(
            "[sudo-spawn] label=\"{}\" stdin=piped stdout=piped stderr=piped stdin_null_after_password=true",
            label
        ));
        let mut child = match cmd.spawn() {
            Ok(child) => child,
            Err(e) => {
                let _ = tx.send(CommandEvent::Line(format!(
                    "Failed to spawn installer: {e}\n"
                )));
                let _ = tx.send(CommandEvent::Done(-1));
                return;
            }
        };
        crate::app::append_debug_log(&format!("[sudo-spawned] label=\"{}\"", label));

        if let Some(mut stdin) = child.stdin.take() {
            let _ = stdin.write_all(password.as_bytes());
            let _ = stdin.write_all(b"\n");
        }

        let tx_out: Sender<CommandEvent> = tx.clone();
        let tx_err: Sender<CommandEvent> = tx.clone();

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

        let status = match child.wait() {
            Ok(status) => status,
            Err(e) => {
                let _ = tx.send(CommandEvent::Line(format!("Installer wait failed: {e}\n")));
                let _ = tx.send(CommandEvent::Done(-1));
                return;
            }
        };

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
        let _ = tx.send(CommandEvent::Done(code));
    });

    Ok(rx)
}

fn stream_reader<R: io::Read>(mut reader: R, tx: &Sender<CommandEvent>) {
    let mut buf = [0u8; 4096];
    loop {
        match reader.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => {
                let chunk = String::from_utf8_lossy(&buf[..n]);
                let _ = tx.send(CommandEvent::Line(chunk.to_string()));
            }
            Err(_) => break,
        }
    }
}
