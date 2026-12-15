//! madctl: the Madness workshop's control CLI.
//!
//! `madctl flags` shows and changes the claude-prime hooks' switches, with
//! where each value came from. Settings follow madness-sdk's settings spec
//! (`madness_settings`), so other tools' settings can join as subcommands.
//!
//! Exit codes: 0 ok, 1 something failed (files, broker), 2 bad input
//! (unknown switch, bad value, a local-only switch sent to a device).

mod flags;
mod mqtt;

use std::path::PathBuf;
use std::process::ExitCode;

use clap::{Args, Parser, Subcommand};
use madness_settings::Registry;

use crate::flags::{Ctx, View};
use crate::mqtt::Broker;

#[derive(Parser)]
#[command(
    name = "madctl",
    version,
    about = "Control the Madness workshop's settings"
)]
struct Cli {
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// The claude-prime hooks' switches (flags.json); lists them with no subcommand
    Flags(FlagsArgs),
}

#[derive(Args)]
#[command(args_conflicts_with_subcommands = true)]
struct FlagsArgs {
    #[command(subcommand)]
    cmd: Option<FlagsCmd>,
    #[command(flatten)]
    list: ReadArgs,
    /// Claude config dir holding hooks_config*.json
    #[arg(long, global = true, value_name = "DIR")]
    claude_dir: Option<PathBuf>,
    /// The registry (default: <claude-dir>/hooks/flags.json)
    #[arg(long, global = true, value_name = "FILE")]
    registry: Option<PathBuf>,
}

#[derive(Args, Clone, Default)]
struct ReadArgs {
    /// Machine to read: its $DeNa name on the broker (default: this one)
    #[arg(short, long)]
    device: Option<String>,
    /// Read this machine's remote layer from the broker, not the hooks' cache
    #[arg(long)]
    live: bool,
    /// Print JSON
    #[arg(long)]
    json: bool,
}

#[derive(Subcommand)]
enum FlagsCmd {
    /// Every switch: value, source (default | local | remote) and warnings
    List(ReadArgs),
    /// One switch's value, for scripts
    Get {
        key: String,
        #[command(flatten)]
        read: ReadArgs,
    },
    /// One switch in full: type, meaning, default, every layer
    Show {
        key: String,
        #[arg(short, long)]
        device: Option<String>,
        #[arg(long)]
        live: bool,
    },
    /// Set a switch: locally, or with --device on that machine's remote layer
    Set {
        key: String,
        value: String,
        /// Write the remote layer of this machine ($DeNa name) on the broker
        #[arg(short, long)]
        device: Option<String>,
        /// Write a key flags.json doesn't list
        #[arg(long)]
        force: bool,
    },
    /// Remove a switch from the local layer, or with --device from that machine's remote layer
    Unset {
        key: String,
        #[arg(short, long)]
        device: Option<String>,
    },
}

/// A failure with its exit code.
#[derive(Debug)]
pub struct Fail {
    pub code: u8,
    pub msg: String,
}

impl Fail {
    pub fn runtime(msg: impl Into<String>) -> Self {
        Fail {
            code: 1,
            msg: msg.into(),
        }
    }

    pub fn usage(msg: impl Into<String>) -> Self {
        Fail {
            code: 2,
            msg: msg.into(),
        }
    }
}

impl From<madness_settings::Error> for Fail {
    fn from(e: madness_settings::Error) -> Self {
        match e {
            madness_settings::Error::BadValue { .. } => Fail::usage(e.to_string()),
            other => Fail::runtime(other.to_string()),
        }
    }
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    let result = match cli.cmd {
        Cmd::Flags(args) => run_flags(args),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(fail) => {
            eprintln!("madctl: {}", fail.msg);
            ExitCode::from(fail.code)
        }
    }
}

fn run_flags(args: FlagsArgs) -> Result<(), Fail> {
    let home = std::env::var_os("HOME")
        .map(PathBuf::from)
        .ok_or_else(|| Fail::runtime("HOME isn't set"))?;
    let claude_dir = args.claude_dir.unwrap_or_else(|| home.join(".claude"));
    let registry_path = args
        .registry
        .unwrap_or_else(|| claude_dir.join("hooks").join("flags.json"));
    let registry = Registry::from_path(&registry_path).map_err(|e| {
        Fail::runtime(format!(
            "{e} (madctl reads the hooks' flags.json; pass --registry)"
        ))
    })?;
    let ctx = Ctx {
        broker: Broker::from_env(&home),
        device: std::env::var("DeNa")
            .ok()
            .filter(|d| !d.is_empty())
            .unwrap_or_else(|| "macbook".to_string()),
        home,
        claude_dir,
        registry_path,
        registry,
    };
    let read = |r: &ReadArgs| View::new(r.device.clone(), r.live, &ctx);
    match args.cmd.unwrap_or(FlagsCmd::List(args.list)) {
        FlagsCmd::List(r) => flags::list(&ctx, &read(&r), r.json),
        FlagsCmd::Get { key, read: r } => flags::get(&ctx, &read(&r), &key, r.json),
        FlagsCmd::Show { key, device, live } => {
            flags::show(&ctx, &View::new(device, live, &ctx), &key)
        }
        FlagsCmd::Set {
            key,
            value,
            device,
            force,
        } => flags::set(&ctx, &key, &value, device.as_deref(), force),
        FlagsCmd::Unset { key, device } => flags::unset(&ctx, &key, device.as_deref()),
    }
}
