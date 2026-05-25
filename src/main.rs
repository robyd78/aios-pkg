use std::io;
use std::path::PathBuf;
use std::process;

use clap::{Parser, Subcommand};

mod app;
mod appimage;
mod deb;
mod desktop;
mod features;
mod flatpak;
mod hub;
mod install;
mod model;
mod services;
mod tarball;
mod ui;
mod wine;

use hub::launch::{LaunchDestination, LaunchPresentation, LaunchRequest};
use services::intent_runtime::launch_intent;

/// CLI: aios-pkg [file.deb]
#[derive(Parser, Debug)]
#[command(name = "aios-pkg")]
struct Args {
    /// Optional launch target such as about, wifi, display, update, or usb.
    target: Option<String>,
    /// Open directly in focused mode with the main sidebar hidden.
    #[arg(long = "focused", short = 'F')]
    focused: bool,
    #[command(subcommand)]
    command: Option<CliCommand>,
}

#[derive(Subcommand, Debug)]
enum CliCommand {
    /// Launch a saved App Shortcut intent such as browser or terminal.
    Intent {
        /// Stable intent id: browser, files, terminal, music, or ai-assistant.
        intent_id: String,
    },
}

fn main() -> Result<(), io::Error> {
    let args = Args::parse();
    if let Some(command) = args.command.as_ref() {
        return handle_cli_command(command);
    }
    let launch = match parse_launch_request(&args) {
        Ok(request) => request,
        Err(message) => {
            eprintln!("error: {message}");
            process::exit(2);
        }
    };
    let file = match parse_file_argument(&args) {
        Ok(file) => file,
        Err(message) => {
            eprintln!("error: {message}");
            process::exit(2);
        }
    };

    if let Err(err) = ui::run(file, launch) {
        eprintln!("error: {err}");
    }

    Ok(())
}

fn handle_cli_command(command: &CliCommand) -> Result<(), io::Error> {
    match command {
        CliCommand::Intent { intent_id } => match launch_intent(intent_id) {
            Ok(()) => Ok(()),
            Err(err) => {
                eprintln!("error: {err}");
                process::exit(1);
            }
        },
    }
}

fn parse_launch_request(args: &Args) -> Result<LaunchRequest, String> {
    if args.command.is_some() {
        if args.focused {
            return Err("--focused is only supported for Hub launch targets.".to_string());
        }
        if args.target.is_some() {
            return Err("Intent commands cannot be combined with Hub launch targets.".to_string());
        }
    }
    if args.target.is_none() && args.focused {
        return Err("--focused requires a Hub launch target.".to_string());
    }

    let presentation = if args.focused {
        LaunchPresentation::Focused
    } else {
        LaunchPresentation::FullHub
    };

    match args.target.as_deref() {
        None => Ok(LaunchRequest::default()),
        Some(target) => {
            let Some(destination) = LaunchDestination::from_cli_keyword(target) else {
                return Ok(LaunchRequest::default());
            };
            Ok(LaunchRequest {
                destination,
                presentation,
            })
        }
    }
}

fn parse_file_argument(args: &Args) -> Result<Option<PathBuf>, String> {
    let Some(target) = args.target.as_ref() else {
        return Ok(None);
    };

    if LaunchDestination::from_cli_keyword(target).is_some() {
        return Ok(None);
    }

    if args.focused {
        return Err("--focused can only be used with a Hub launch target.".to_string());
    }

    Ok(Some(PathBuf::from(target)))
}
