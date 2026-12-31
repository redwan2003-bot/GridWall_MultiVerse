#![cfg_attr(all(windows, not(test)), windows_subsystem = "windows")]

//! GridMat desktop entrypoint dispatching cleanly between resident `--daemon`
//! and on-demand `--settings` processes.

use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("--settings") => match cuttingmat_desktop::ui::run_settings_ui() {
            Ok(()) => ExitCode::SUCCESS,
            Err(err) => {
                eprintln!(
                    "gridmat-settings error: {}",
                    cuttingmat_desktop::redact_pii(&err)
                );
                ExitCode::FAILURE
            }
        },
        Some("--hud-auto") => match cuttingmat_desktop::ui::run_glass_hud_popup() {
            Ok(()) => ExitCode::SUCCESS,
            Err(err) => {
                eprintln!(
                    "gridmat-hud error: {}",
                    cuttingmat_desktop::redact_pii(&err)
                );
                ExitCode::FAILURE
            }
        },
        Some("--help" | "-h") => {
            println!(
                "cuttingmat-desktop {}\n\n\
                 USAGE:\n  \
                   cuttingmat-desktop [--daemon]    Run event-driven display-sync daemon\n  \
                   cuttingmat-desktop --settings    Open standalone settings & calibration UI\n  \
                   cuttingmat-desktop --hud-auto    Show centered glassmorphism update popup\n  \
                   cuttingmat-desktop --version     Print version\n  \
                   cuttingmat-desktop --help        Print help",
                cuttingmat_core::core_version()
            );
            ExitCode::SUCCESS
        }
        Some("--version" | "-V") => {
            println!("cuttingmat-desktop {}", cuttingmat_core::core_version());
            ExitCode::SUCCESS
        }
        None | Some("--daemon") => match cuttingmat_desktop::daemon::run_daemon() {
            Ok(()) => ExitCode::SUCCESS,
            Err(err) => {
                eprintln!(
                    "gridmat-daemon error: {}",
                    cuttingmat_desktop::redact_pii(&err.to_string())
                );
                ExitCode::FAILURE
            }
        },
        Some(other) => {
            eprintln!("unknown argument: {other}\nRun with --help for usage.");
            ExitCode::from(2)
        }
    }
}
