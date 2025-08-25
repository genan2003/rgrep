mod cli;
mod search;

use cli::parse_args;
use search::{grep_path, grep_reader};
use std::io::{self, BufRead, stdin};

fn main() -> io::Result<()> {
    let config = parse_args();

    let mut print_line = |line: &str| println!("{line}");

    if config.files.is_empty() {
        let stdin = io::stdin();
        let reader = stdin.lock();
        grep_reader(&config.pattern, reader, None, &mut print_line)
    } else {
        for file in &config.files {
            if let Err(e) = grep_path(&config.pattern, file, &mut print_line) {
                eprintln!("{}: {e}", file.display());
            }
        }

        Ok(())
    }
}

