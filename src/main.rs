use clap::{Arg, Command};
use colored::*;
use ignore::WalkBuilder;
use rayon::prelude::*;
use regex::RegexBuilder;
use serde::Serialize;
use std::{
    collections::VecDeque,
    fs::File,
    io::{self, BufRead, BufReader},
    path::PathBuf,
};

#[derive(Serialize)]
struct MatchJson {
    file: String,
    line_number: usize,
    line: String,
}

fn main() -> io::Result<()> {
    let matches = Command::new("rgrep")
        .version("3.0")
        .about("Rust-powered grep with Phase 3 features")
        .arg(Arg::new("pattern").required(true).num_args(1..))
        .arg(Arg::new("path").default_value("."))
        .arg(
            Arg::new("ignore-case")
                .short('i')
                .long("ignore-case")
                .action(clap::ArgAction::SetTrue)
                .help("Perform case-insensitive search"),
        )
        .arg(
            Arg::new("recursive")
                .short('r')
                .long("recursive")
                .action(clap::ArgAction::SetTrue)
                .help("Search directories recursively"),
        )
        .arg(
            Arg::new("color")
                .long("color")
                .action(clap::ArgAction::SetTrue)
                .help("Highlight matching text in output"),
        )
        .arg(
            Arg::new("count")
                .short('c')
                .long("count")
                .action(clap::ArgAction::SetTrue)
                .help("Show only match counts per file"),
        )
        .arg(
            Arg::new("files-with-matches")
                .short('l')
                .long("files-with-matches")
                .action(clap::ArgAction::SetTrue)
                .help("Show only file names with matches"),
        )
        .arg(
            Arg::new("json")
                .long("json")
                .action(clap::ArgAction::SetTrue)
                .help("Output results in JSON format"),
        )
        .get_matches();

    let patterns: Vec<String> = matches
        .get_many::<String>("pattern")
        .unwrap()
        .map(|s| s.to_string())
        .collect();

    let ignore_case = matches.get_flag("ignore-case");
    let recursive = matches.get_flag("recursive");
    let colorize = matches.get_flag("color");
    let count_only = matches.get_flag("count");
    let list_files = matches.get_flag("files-with-matches");
    let json_output = matches.get_flag("json");

    let before = matches.get_one::<usize>("before").copied();
    let after = matches.get_one::<usize>("after").copied();
    let context = matches.get_one::<usize>("context").copied();
    let (before, after) = match (before, after, context) {
        (Some(b), Some(a), _) => (b, a),
        (None, None, Some(c)) => (c, c),
        (Some(b), None, Some(c)) => (b, c),
        (None, Some(a), Some(c)) => (c, a),
        (b, a, _) => (b.unwrap_or(0), a.unwrap_or(0)),
    };

    let pattern_str = patterns.join("|");
    let regex = RegexBuilder::new(&pattern_str)
        .case_insensitive(ignore_case)
        .build()
        .expect("Invalid regex");

    let path = matches.get_one::<String>("path").unwrap();

    let walker = WalkBuilder::new(path)
        .hidden(false)
        .ignore(true) // respect .gitignore
        .git_ignore(true)
        .git_exclude(true)
        .build();

    let results: Vec<_> = walker
        .par_bridge() // rayon
        .filter_map(|entry| entry.ok())
        .filter(|e| e.file_type().map(|ft| ft.is_file()).unwrap_or(false))
        .map(|entry| {
            search_file(
                entry.path().to_path_buf(),
                &regex,
                colorize,
                before,
                after,
                count_only,
                list_files,
                json_output,
            )
        })
        .filter_map(|r| r)
        .flatten()
        .collect();

    if json_output {
        let json = serde_json::to_string_pretty(&results).unwrap();
        println!("{}", json);
    }

    Ok(())
}

fn search_file(
    path: PathBuf,
    regex: &regex::Regex,
    colorize: bool,
    before: usize,
    after: usize,
    count_only: bool,
    list_files: bool,
    json_output: bool,
) -> Option<Vec<MatchJson>> {
    let file = File::open(&path).ok()?;
    let reader = BufReader::new(file);
    let mut results_json = Vec::new();

    let mut before_buf: VecDeque<String> = VecDeque::with_capacity(before);
    let mut after_remaining = 0usize;
    let mut match_count = 0usize;
    let mut file_has_match = false;
    let mut lines: Vec<String> = reader.lines().filter_map(Result::ok).collect();

    let total_lines = lines.len();

    for (i, line) in lines.iter().enumerate() {
        let is_match = regex.is_match(line);
        if is_match {
            file_has_match = true;
            match_count += 1;
            if json_output {
                results_json.push(MatchJson {
                    file: path.display().to_string(),
                    line_number: i + 1,
                    line: line.to_string(),
                });
            } else if !count_only && !list_files {
                // Print before context
                for (j, ctx_line) in before_buf.iter().enumerate() {
                    println!("{}-{}-{}", path.display(), i + 1 - before + j, ctx_line);
                }

                // Matched line
                if colorize {
                    let highlighted = regex
                        .replace_all(line, |caps: &regex::Captures| {
                            caps[0].red().bold().to_string()
                        })
                        .to_string();
                    println!("{}:{}:{}", path.display(), i + 1, highlighted);
                } else {
                    println!("{}:{}:{}", path.display(), i + 1, line);
                }

                // Set after counter
                after_remaining = after;
            }
        } else if after_remaining > 0 && !count_only && !list_files {
            println!("{}-{}-{}", path.display(), i + 1, line);
            after_remaining -= 1;
        }

        if before > 0 {
            if before_buf.len() == before {
                before_buf.pop_front();
            }
            before_buf.push_back(line.clone());
        }
    }

    if count_only && file_has_match && !json_output {
        println!("{}:{}", path.display(), match_count);
    }

    if list_files && file_has_match && !json_output {
        println!("{}", path.display());
    }

    if file_has_match {
        Some(results_json)
    } else {
        None
    }
}

