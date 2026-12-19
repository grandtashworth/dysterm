//! Command line.

use std::path::PathBuf;

use clap::Parser;

#[derive(Parser, Debug, Clone, Default)]
#[command(version, about = "A terminal drawn as a console still running in a building nobody maintains")]
pub struct Cli {
    /// Run this instead of a shell. Takes everything after it, so put it last
    #[arg(short = 'e', long = "command", value_name = "COMMAND", num_args = 1.., allow_hyphen_values = true)]
    pub command: Vec<String>,

    /// Open files in Vim, in Dysterm's colours
    #[arg(long, value_name = "FILE", num_args = 0.., conflicts_with = "command")]
    pub edit: Option<Vec<String>>,

    /// Start in this directory
    #[arg(short = 'd', long, value_name = "DIR")]
    pub working_directory: Option<PathBuf>,

    /// Set the dial for this window, 1 to 10
    #[arg(short, long, value_name = "N", value_parser = clap::value_parser!(u8).range(1..=10))]
    pub level: Option<u8>,

    /// No motion: no grain, flicker, faults or blinking
    #[arg(long)]
    pub still: bool,

    /// Keep the window open after the command ends
    #[arg(long)]
    pub hold: bool,

    /// Start in full screen
    #[arg(long)]
    pub fullscreen: bool,

    /// Use this config file
    #[arg(long, value_name = "FILE")]
    pub config: Option<PathBuf>,

    /// Print the default config file and exit
    #[arg(long)]
    pub print_config: bool,

    /// Draw one frame to a PNG without opening a window, and exit
    #[arg(long, value_name = "FILE")]
    pub snapshot: Option<PathBuf>,

    /// Size of the snapshot in pixels
    #[arg(long, value_name = "WxH", default_value = "1280x800", value_parser = parse_size, requires = "snapshot")]
    pub snapshot_size: (u32, u32),

    /// How long to let the command run before the snapshot, in milliseconds
    #[arg(long, value_name = "MS", default_value_t = 800, requires = "snapshot")]
    pub snapshot_after: u64,

    /// Let faults run for this long, then on to the next one
    #[arg(long, value_name = "SECONDS", default_value_t = 0.0, requires = "snapshot")]
    pub snapshot_uptime: f64,

    /// Display scale of the snapshot
    #[arg(long, value_name = "FACTOR", default_value_t = 1.0, requires = "snapshot")]
    pub snapshot_scale: f32,

    /// Draw the service panel in the snapshot
    #[arg(long, requires = "snapshot")]
    pub snapshot_panel: bool,
}

fn parse_size(s: &str) -> Result<(u32, u32), String> {
    let (w, h) = s.split_once(['x', 'X']).ok_or("use WIDTHxHEIGHT, like 1280x800")?;
    let part = |v: &str| v.trim().parse::<u32>().ok().filter(|v| (16..=8192).contains(v));
    part(w).zip(part(h)).ok_or_else(|| "each side must be 16 to 8192".into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::CommandFactory;

    #[test]
    fn definition_is_sound() {
        Cli::command().debug_assert();
    }

    #[test]
    fn command_takes_everything_after_it() {
        let c = Cli::try_parse_from(["dysterm", "--level", "7", "-e", "ls", "-la", "--level", "x"]).unwrap();
        assert_eq!(c.command, ["ls", "-la", "--level", "x"]);
        assert_eq!(c.level, Some(7));
    }

    #[test]
    fn edit_with_and_without_files() {
        assert_eq!(Cli::try_parse_from(["dysterm", "--edit"]).unwrap().edit, Some(vec![]));
        assert_eq!(
            Cli::try_parse_from(["dysterm", "--edit", "a", "b"]).unwrap().edit,
            Some(vec!["a".into(), "b".into()])
        );
        assert_eq!(Cli::try_parse_from(["dysterm"]).unwrap().edit, None);
    }

    #[test]
    fn the_manual_covers_every_option() {
        let manual = include_str!("../packaging/dysterm.1").replace("\\-", "-");
        for option in Cli::command().get_arguments().filter_map(|a| a.get_long()) {
            assert!(manual.contains(&format!("--{option}")), "--{option} is not in packaging/dysterm.1");
        }
    }

    #[test]
    fn bad_values_are_refused() {
        assert!(Cli::try_parse_from(["dysterm", "--level", "11"]).is_err());
        assert!(Cli::try_parse_from(["dysterm", "--snapshot", "x.png", "--snapshot-size", "9"]).is_err());
    }
}
