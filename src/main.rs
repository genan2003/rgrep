use aho_corasick::AhoCorasick;
use clap::{Arg, Command};
use colored::*;
use ignore::WalkBuilder;
use rayon::prelude::*;
use regex::{Regex, RegexBuilder};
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
        .version("4.1-fast")
        .about("Rust grep clone – optimised")
        .arg(Arg::new("pattern").required(true).num_args(1..))
        .arg(Arg::new("path").default_value("."))
        .arg(
            Arg::new("ignore-case")
                .short('i')
                .long("ignore-case")
                .action(clap::ArgAction::SetTrue),
        )
        .arg(
            Arg::new("fixed-strings")
                .short('F')
                .long("fixed-strings")
                .action(clap::ArgAction::SetTrue),
        )
        .arg(
            Arg::new("color")
                .long("color")
                .action(clap::ArgAction::SetTrue),
        )
        .arg(
            Arg::new("count")
                .short('c')
                .long("count")
                .action(clap::ArgAction::SetTrue),
        )
        .arg(
            Arg::new("files-with-matches")
                .short('l')
                .long("files-with-matches")
                .action(clap::ArgAction::SetTrue),
        )
        .arg(
            Arg::new("json")
                .long("json")
                .action(clap::ArgAction::SetTrue),
        )
        .get_matches();

    let patterns: Vec<String> = matches
        .get_many::<String>("pattern")
        .unwrap()
        .map(|s| s.to_string())
        .collect();

    let ignore_case = matches.get_flag("ignore-case");
    let fixed_strings = matches.get_flag("fixed-strings");
    let colorize = matches.get_flag("color");
    let count_only = matches.get_flag("count");
    let list_files = matches.get_flag("files-with-matches");
    let json_output = matches.get_flag("json");
    let path = matches.get_one::<String>("path").unwrap();

    // Compile matchers ONCE
    let regex;
    let ac;
    if fixed_strings {
        let pats: Vec<String> = if ignore_case {
            patterns.iter().map(|p| p.to_lowercase()).collect()
        } else {
            patterns.clone()
        };
        ac = Some(AhoCorasick::new(&pats).unwrap());
        regex = None;
    } else {
        regex = Some(
            RegexBuilder::new(&patterns.join("|"))
                .case_insensitive(ignore_case)
                .build()
                .expect("Invalid regex"),
        );
        ac = None;
    }

    let walker = WalkBuilder::new(path)
        .hidden(false)
        .ignore(true)
        .git_ignore(true)
        .git_exclude(true)
        .build();

    // Gather entries first – skip Rayon if small
    let entries: Vec<_> = walker
        .filter_map(|e| e.ok())
        .filter(|e| e.file_type().map(|ft| ft.is_file()).unwrap_or(false))
        .collect();

    let results: Vec<_> = if entries.len() < 10 {
        entries
            .into_iter()
            .filter_map(|entry| {
                search_file(
                    entry.path().to_path_buf(),
                    &patterns,
                    regex.as_ref(),
                    ac.as_ref(),
                    ignore_case,
                    colorize,
                    count_only,
                    list_files,
                    json_output,
                )
            })
            .flatten()
            .collect()
    } else {
        entries
            .into_par_iter()
            .filter_map(|entry| {
                search_file(
                    entry.path().to_path_buf(),
                    &patterns,
                    regex.as_ref(),
                    ac.as_ref(),
                    ignore_case,
                    colorize,
                    count_only,
                    list_files,
                    json_output,
                )
            })
            .flatten()
            .collect()
    };

    if json_output {
        println!("{}", serde_json::to_string_pretty(&results).unwrap());
    }

    Ok(())
}

fn search_file(
    path: PathBuf,
    patterns: &[String],
    regex: Option<&Regex>,
    ac: Option<&AhoCorasick>,
    ignore_case: bool,
    colorize: bool,
    count_only: bool,
    list_files: bool,
    json_output: bool,
) -> Option<Vec<MatchJson>> {
    let mut results_json = Vec::new();
    let mut match_count = 0usize;
    let mut file_has_match = false;

    let file = File::open(&path).ok()?;
    let mut buf = String::new();
    let mut reader = BufReader::new(file);
    let mut line_no = 1;

    while reader.read_line(&mut buf).ok()? > 0 {
        let line_stripped = buf.trim_end_matches(&['\n', '\r'][..]);

        let is_match = if let Some(re) = regex {
            re.is_match(line_stripped)
        } else if let Some(acm) = ac {
            if acm.patterns_len() == 1 && ignore_case {
                let needle = &patterns[0];
                line_stripped
                    .to_lowercase()
                    .contains(&needle.to_lowercase())
            } else {
                acm.is_match(line_stripped)
            }
        } else {
            false
        };

        if is_match {
            file_has_match = true;
            match_count += 1;
            if json_output {
                results_json.push(MatchJson {
                    file: path.display().to_string(),
                    line_number: line_no,
                    line: line_stripped.to_string(),
                });
            } else if !count_only && !list_files {
                if colorize {
                    if let Some(re) = regex {
                        let highlighted = re
                            .replace_all(line_stripped, |caps: &regex::Captures| {
                                caps[0].red().bold().to_string()
                            });
                        println!("{}:{}:{}", path.display(), line_no, highlighted);
                    } else {
                        println!(
                            "{}:{}:{}",
                            path.display(),
                            line_no,
                            line_stripped.red().bold()
                        );
                    }
                } else {
                    println!("{}:{}:{}", path.display(), line_no, line_stripped);
                }
            }
        }

        buf.clear();
        line_no += 1;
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
