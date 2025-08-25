use clap::Parser;
use std::path::PathBuf;

#[derive(Debug, Parser)]
#[command(name = "rgrep", about = "Rust grep clone")]
pub struct Config {
    /// Pattern to search for
    pub pattern: String,

    /// Files to search in (optional, reads stdin if none)
    pub files: Vec<PathBuf>,

    /// Case-insensitive search
    #[arg(short = 'i', long)]
    pub ignore_case: bool,

    /// Use regex (default: literal search)
    #[arg(short = 'E', long)]
    pub regex: bool,

    /// Invert match
    #[arg(short = 'v', long)]
    pub invert: bool,

    /// Count matches only
    #[arg(short = 'c', long)]
    pub count: bool,
}

pub fn parse_args() -> Config {
    Config::parse()
}

