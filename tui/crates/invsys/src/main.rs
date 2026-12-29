//! `invsys`: keyboard-only terminal client for the Inventory Suite backend.
#![forbid(unsafe_code)]

use std::path::PathBuf;
use std::process::ExitCode;
use std::time::Duration;

use anyhow::{Context, Result};
use clap::{Parser, Subcommand};
use inv_api::{ApiError, Client, ClientConfig, Fingerprint};
use inv_tui::{AppState, Runtime, Session, Theme};
use serde::Deserialize;

/// Exit codes (SPEC §7).
const EXIT_USER_ERROR: u8 = 1;
const EXIT_UNREACHABLE: u8 = 3;

#[derive(Parser, Debug)]
#[command(
    name = "invsys",
    version,
    about = "Keyboard-only terminal client for Inventory Suite"
)]
struct Cli {
    /// Backend URL, e.g. `https://192.168.1.10:8000`
    #[arg(long, env = "INVSYS_SERVER", global = true)]
    server: Option<String>,

    /// SHA-256 fingerprint of the backend's TLS certificate (printed when the
    /// backend first starts). Pins that certificate instead of using system CAs.
    #[arg(long, env = "INVSYS_CERT_FINGERPRINT", global = true)]
    cert_fingerprint: Option<String>,

    /// Use the demo database (same as the web app's demo mode).
    #[arg(long, env = "INVSYS_DEMO", global = true)]
    demo: bool,

    /// Pre-fill the sign-in username.
    #[arg(long, short, env = "INVSYS_USER")]
    user: Option<String>,

    /// Config file [default: ~/.config/invsys/config.toml]
    #[arg(long, env = "INVSYS_CONFIG", global = true)]
    config: Option<PathBuf>,

    #[command(subcommand)]
    command: Option<Command>,
}

#[derive(Subcommand, Debug)]
enum Command {
    /// Check that the server is reachable and its certificate is trusted.
    Ping,
    /// Print the config file path and the settings in effect.
    Config,
}

/// `~/.config/invsys/config.toml`. Precedence: flag > env > file > default.
#[derive(Deserialize, Default, Debug)]
#[serde(deny_unknown_fields)]
struct FileConfig {
    server: Option<String>,
    cert_fingerprint: Option<String>,
    demo: Option<bool>,
    username: Option<String>,
    reports_dir: Option<PathBuf>,
    /// Set false to force monochrome even without `NO_COLOR`.
    color: Option<bool>,
    timeout_secs: Option<u64>,
}

struct Settings {
    client: ClientConfig,
    username: Option<String>,
    reports_dir: PathBuf,
    theme: Theme,
    config_path: PathBuf,
    log_dir: PathBuf,
}

fn dirs() -> Option<directories::ProjectDirs> {
    directories::ProjectDirs::from("", "", "invsys")
}

fn load_settings(cli: &Cli) -> Result<Settings> {
    let config_path = cli
        .config
        .clone()
        .or_else(|| dirs().map(|d| d.config_dir().join("config.toml")))
        .unwrap_or_else(|| PathBuf::from("invsys.toml"));
    let file: FileConfig = match std::fs::read_to_string(&config_path) {
        Ok(text) => {
            toml::from_str(&text).with_context(|| format!("reading {}", config_path.display()))?
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => FileConfig::default(),
        Err(e) => return Err(e).with_context(|| format!("reading {}", config_path.display())),
    };
    let server = cli
        .server
        .clone()
        .or(file.server)
        .unwrap_or_else(|| "https://localhost:8000".to_owned());
    let cert_fingerprint = cli
        .cert_fingerprint
        .clone()
        .or(file.cert_fingerprint)
        .filter(|s| !s.trim().is_empty())
        .map(|s| Fingerprint::parse(&s))
        .transpose()
        .context("invalid --cert-fingerprint")?;
    let home = std::env::var_os("HOME").map_or_else(|| PathBuf::from("."), PathBuf::from);
    let theme = if file.color == Some(false) {
        Theme::mono()
    } else {
        Theme::from_env()
    };
    let log_dir = dirs()
        .and_then(|d| d.state_dir().map(std::path::Path::to_path_buf))
        .or_else(|| dirs().map(|d| d.data_local_dir().to_path_buf()))
        .unwrap_or_else(std::env::temp_dir);
    Ok(Settings {
        client: ClientConfig {
            base_url: server,
            cert_fingerprint,
            demo: cli.demo || file.demo.unwrap_or(false),
            timeout: Duration::from_secs(file.timeout_secs.unwrap_or(10)),
        },
        username: cli.user.clone().or(file.username),
        reports_dir: file
            .reports_dir
            .unwrap_or_else(|| home.join("invsys-reports")),
        theme,
        config_path,
        log_dir,
    })
}

/// Logs go to a file only: the TUI owns stdout (SPEC §2).
fn init_logging(dir: &std::path::Path) -> Option<tracing_appender::non_blocking::WorkerGuard> {
    std::fs::create_dir_all(dir).ok()?;
    let appender = tracing_appender::rolling::never(dir, "invsys.log");
    let (writer, guard) = tracing_appender::non_blocking(appender);
    let filter = tracing_subscriber::EnvFilter::try_from_env("INVSYS_LOG")
        .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info"));
    tracing_subscriber::fmt()
        .with_writer(writer)
        .with_ansi(false)
        .with_env_filter(filter)
        .init();
    Some(guard)
}

/// Local date for the header. Must run before the tokio runtime starts
/// threads: reading the local UTC offset is only sound single-threaded.
fn today() -> String {
    let format = time::macros::format_description!("[month]/[day]/[year repr:last_two]");
    time::OffsetDateTime::now_local()
        .unwrap_or_else(|_| time::OffsetDateTime::now_utc())
        .format(&format)
        .unwrap_or_default()
}

/// Restores the terminal however we leave the TUI (`ratatui::init` also
/// installs a panic hook that restores before the panic message prints).
struct TerminalGuard;

impl Drop for TerminalGuard {
    fn drop(&mut self) {
        ratatui::restore();
    }
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    let settings = match load_settings(&cli) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("invsys: {e:#}");
            return ExitCode::from(EXIT_USER_ERROR);
        }
    };
    let today = today();
    let runtime = match tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
    {
        Ok(rt) => rt,
        Err(e) => {
            eprintln!("invsys: cannot start async runtime: {e}");
            return ExitCode::FAILURE;
        }
    };
    let client = match Client::new(&settings.client) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("invsys: {e}");
            return ExitCode::from(EXIT_USER_ERROR);
        }
    };
    match cli.command {
        Some(Command::Config) => {
            println!("config file:  {}", settings.config_path.display());
            println!("server:       {}", client.base_url());
            println!("pinned cert:  {}", settings.client.cert_fingerprint.map_or_else(|| "(system roots)".into(), |f| f.to_string()));
            println!("demo db:      {}", client.is_demo());
            println!("reports dir:  {}", settings.reports_dir.display());
            println!("log file:     {}", settings.log_dir.join("invsys.log").display());
            ExitCode::SUCCESS
        }
        Some(Command::Ping) => runtime.block_on(async {
            match client.health().await {
                Ok(()) => {
                    println!("ok: {} reachable{}", client.base_url(), if client.is_demo() { " (demo db)" } else { "" });
                    ExitCode::SUCCESS
                }
                Err(e @ ApiError::Unreachable(_)) => {
                    eprintln!("invsys: {e}");
                    if settings.client.cert_fingerprint.is_none() && e.to_string().contains("certificate") {
                        eprintln!("hint: for the backend's self-signed certificate pass --cert-fingerprint <SHA-256>");
                    }
                    ExitCode::from(EXIT_UNREACHABLE)
                }
                Err(e) => {
                    eprintln!("invsys: {e}");
                    ExitCode::from(EXIT_USER_ERROR)
                }
            }
        }),
        None => {
            let _log_guard = init_logging(&settings.log_dir);
            tracing::info!(server = client.base_url(), demo = client.is_demo(), "starting");
            let session = Session { server: host_of(client.base_url()), demo: client.is_demo(), today };
            let state = AppState::new(session, settings.theme, settings.username);
            let app = Runtime { client, reports_dir: settings.reports_dir };
            let result = runtime.block_on(async {
                let mut terminal = ratatui::init();
                let _guard = TerminalGuard;
                app.run(&mut terminal, state).await
            });
            match result {
                Ok(()) => ExitCode::SUCCESS,
                Err(e) => {
                    tracing::error!(error = %e, "terminal error");
                    eprintln!("invsys: terminal error: {e}");
                    ExitCode::FAILURE
                }
            }
        }
    }
}

/// `https://192.168.1.10:8000` -> `192.168.1.10:8000` for the header.
fn host_of(url: &str) -> String {
    url.split("://").nth(1).unwrap_or(url).to_owned()
}
