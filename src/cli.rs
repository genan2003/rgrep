use std::path::PathBuf;

#[derive(Debug)]
pub struct Config {
    pub pattern: String,
    pub files: Vec<PathBuf>,
}

pub fn parse_args() -> Config {
    let mut args = std::env::args().skip(1);
    let pattern = args
        .next()
        .expect("Usage: rgrep <pattern> [file1 file2 ...]");
    let files = args.map(PathBuf::from).collect();
    Config { pattern, files }
}
