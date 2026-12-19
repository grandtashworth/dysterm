use std::process::ExitCode;

use clap::Parser;
use dysterm::cli::Cli;
use dysterm::config::{Config, EXAMPLE};
use dysterm::dial::Level;
use dysterm::session::Command;
use dysterm::{app, editor, snapshot};

fn main() -> ExitCode {
    // The graphics libraries are talkative; only their errors are news.
    let filter = env_logger::Env::default().default_filter_or("warn,wgpu_hal=error,wgpu_core=error,naga=error");
    env_logger::Builder::from_env(filter).init();
    match run(Cli::parse()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("dysterm: {e}");
            ExitCode::FAILURE
        }
    }
}

fn run(cli: Cli) -> Result<(), String> {
    if cli.print_config {
        print!("{EXAMPLE}");
        return Ok(());
    }

    let path = cli.config.clone().or_else(Config::path);
    let mut config = match &path {
        // A file named on the command line has to exist.
        Some(p) if cli.config.is_some() && !p.exists() => return Err(format!("{}: no such file", p.display())),
        Some(p) => Config::load(p).unwrap_or_else(|e| {
            // Better a terminal with the wrong colours than no terminal.
            eprintln!("dysterm: {e}\ndysterm: using the default settings");
            Config::default()
        }),
        None => Config::default(),
    };
    if let Some(level) = cli.level {
        config.set_level(Level::new(level as i64));
    }
    if cli.still {
        config.signal.still = Some(true);
    }

    let argv = match &cli.edit {
        Some(files) => editor::command(&config.terminal.editor, files)?,
        None => cli.command.clone(),
    };
    let dir = cli.working_directory.clone().or_else(|| std::env::current_dir().ok());
    if let Some(d) = cli.working_directory.as_ref().filter(|d| !d.is_dir()) {
        return Err(format!("{}: not a directory", d.display()));
    }
    let command = Command { argv, dir, hold: cli.hold };

    match &cli.snapshot {
        Some(file) => snapshot::take(file, &cli, &config, &command),
        None => app::run(config, path, command, cli.fullscreen),
    }
}
