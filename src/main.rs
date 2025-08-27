use aho_corasick::{AhoCorasick, AhoCorasickBuilder};
use clap::{Arg, Command};
use colored::*;
use ignore::WalkBuilder;
use memmap2::Mmap;
use memchr::{memchr, memchr_iter};
use rayon::prelude::*;
use regex_automata::meta::Regex as MetaRegex;
use serde::Serialize;
use std::{
    fs::File,
    io::{self, Read},
    path::PathBuf,
};

#[derive(Serialize)]
struct MatchJson {
    file: String,
    line_number: usize,
    line: String,
}

const MMAP_THRESHOLD: u64 = 1 * 1024 * 1024;
const PAR_CHUNK_SIZE: usize = 8 * 1024 * 1024;

fn main() -> io::Result<()> {
    let matches = Command::new("rgrep")
        .version("6.0-ultra")
        .about("Rust grep clone — match-first, slice-later")
        .arg(Arg::new("pattern").required(true).num_args(1..))
        .arg(Arg::new("path").default_value("."))
        .arg(Arg::new("ignore-case").short('i').long("ignore-case").action(clap::ArgAction::SetTrue))
        .arg(Arg::new("fixed-strings").short('F').long("fixed-strings").action(clap::ArgAction::SetTrue))
        .arg(Arg::new("color").long("color").action(clap::ArgAction::SetTrue))
        .arg(Arg::new("count").short('c').long("count").action(clap::ArgAction::SetTrue))
        .arg(Arg::new("files-with-matches").short('l').long("files-with-matches").action(clap::ArgAction::SetTrue))
        .arg(Arg::new("json").long("json").action(clap::ArgAction::SetTrue))
        .get_matches();

    let patterns: Vec<String> = matches.get_many::<String>("pattern").unwrap().map(|s| s.to_string()).collect();
    let ignore_case = matches.get_flag("ignore-case");
    let fixed_strings = matches.get_flag("fixed-strings");
    let colorize = matches.get_flag("color");
    let count_only = matches.get_flag("count");
    let list_files = matches.get_flag("files-with-matches");
    let json_output = matches.get_flag("json");
    let path = matches.get_one::<String>("path").unwrap();

    let ac = if fixed_strings {
        Some(
            AhoCorasickBuilder::new()
                .ascii_case_insensitive(ignore_case)
                .build(&patterns)
                .expect("invalid fixed patterns"),
        )
    } else {
        None
    };
    let meta_re = if fixed_strings {
        None
    } else {
        let pat = if ignore_case {
            format!("(?i:{})", patterns.join("|"))
        } else {
            patterns.join("|")
        };
        Some(MetaRegex::new(&pat).expect("invalid regex"))
    };

    let walker = WalkBuilder::new(path)
        .hidden(false)
        .ignore(true)
        .git_ignore(true)
        .git_exclude(true)
        .build();

    let entries: Vec<_> = walker
        .filter_map(|e| e.ok())
        .filter(|e| e.file_type().map(|ft| ft.is_file()).unwrap_or(false))
        .collect();

    let total_size: u64 = entries.iter().filter_map(|e| e.metadata().ok().map(|m| m.len())).sum();
    let parallel = entries.len() >= 8 || total_size >= 8 * 1024 * 1024;

    let results: Vec<_> = if parallel {
        entries
            .into_par_iter()
            .filter_map(|entry| {
                process_file(
                    entry.path().to_path_buf(),
                    meta_re.as_ref(),
                    ac.as_ref(),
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
            .into_iter()
            .filter_map(|entry| {
                process_file(
                    entry.path().to_path_buf(),
                    meta_re.as_ref(),
                    ac.as_ref(),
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

fn process_file(
    path: PathBuf,
    meta_re: Option<&MetaRegex>,
    ac: Option<&AhoCorasick>,
    colorize: bool,
    count_only: bool,
    list_files: bool,
    json_output: bool,
) -> Option<Vec<MatchJson>> {
    let meta = path.metadata().ok()?;
    let size = meta.len();

    // Own the file bytes for the duration of this function
    let hay_vec: Vec<u8> = if size >= MMAP_THRESHOLD {
        let file = File::open(&path).ok()?;
        let mmap = unsafe { Mmap::map(&file).ok()? };
        mmap.to_vec()
    } else {
        let mut buf = Vec::with_capacity(size as usize + 1);
        File::open(&path).ok()?.read_to_end(&mut buf).ok()?;
        buf
    };
    let hay: &[u8] = &hay_vec;

    // Fast path for list_files mode (non‑JSON)
    if list_files && !json_output {
        let found = if let Some(acm) = ac {
            acm.find(hay).is_some()
        } else if let Some(re) = meta_re {
            re.find(hay).is_some()
        } else {
            false
        };
        if found {
            println!("{}", path.display());
            return Some(Vec::new());
        } else {
            return None;
        }
    }

    // Precompute newline positions
    let newline_pos: Vec<usize> = memchr_iter(b'\n', hay).collect();

    let mut results_json_all: Vec<MatchJson> = Vec::new();
    let mut any = false;
    let mut total_count = 0usize;

    if hay.len() >= PAR_CHUNK_SIZE {
        let starts = chunk_starts(hay, PAR_CHUNK_SIZE);
        let pairs: Vec<(usize, usize)> = starts.windows(2).map(|w| (w[0], w[1])).collect();

        let path_s = &path;
        let nl_s = &newline_pos;

        let partials: Vec<(usize, Vec<MatchJson>)> = pairs
            .into_par_iter()
            .map(|(s, e)| scan_chunk(hay, s, e, meta_re, ac, path_s, nl_s, colorize, count_only, json_output))
            .collect();

        for (c, v) in partials {
            if c > 0 {
                any = true;
                total_count += c;
                if json_output {
                    results_json_all.extend(v);
                }
            }
        }
    } else {
        let (c, v) = scan_chunk(hay, 0, hay.len(), meta_re, ac, &path, &newline_pos, colorize, count_only, json_output);
        if c > 0 {
            any = true;
            total_count = c;
            if json_output {
                results_json_all = v;
            }
        }
    }

    if count_only && any && !json_output {
        println!("{}:{}", path.display(), total_count);
    }

    if any {
        Some(results_json_all)
    } else {
        None
    }
}

fn chunk_starts(hay: &[u8], chunk: usize) -> Vec<usize> {
    let mut starts = vec![0];
    let mut pos = 0;
    while pos < hay.len() {
        let end = (pos + chunk).min(hay.len());
        let end_aligned = match memchr(b'\n', &hay[end..]) {
            Some(off) => end + off + 1,
            None => hay.len(),
        };
        if end_aligned == *starts.last().unwrap() {
            break;
        }
        starts.push(end_aligned);
        pos = end_aligned;
    }
    if *starts.last().unwrap() != hay.len() {
        starts.push(hay.len());
    }
    starts
}

fn scan_chunk(
    hay: &[u8],
    s: usize,
    e: usize,
    meta_re: Option<&MetaRegex>,
    ac: Option<&AhoCorasick>,
    path: &PathBuf,
    nl: &[usize],
    colorize: bool,
    count_only: bool,
    json_output: bool,
) -> (usize, Vec<MatchJson>) {
    let mut count = 0usize;
    let mut out_json = Vec::new();

    match (ac, meta_re) {
        (Some(acm), None) => {
            for m in acm.find_iter(&hay[s..e]) {
                let s_abs = s + m.start();
                let e_abs = s + m.end();
                count += 1;
                emit_match(hay, path, s_abs, e_abs, nl, colorize, count_only, json_output, &mut out_json);
            }
        }
        (None, Some(re)) => {
            let mut off = 0;
            while off < e - s {
                if let Some(m) = re.find(&hay[s + off..e]) {
                    let s_abs = s + off + m.start();
                    let e_abs = s + off + m.end();
                    count += 1;
                    emit_match(hay, path, s_abs, e_abs, nl, colorize, count_only, json_output, &mut out_json);
                    off += m.end();
                } else {
                    break;
                }
            }
        }
        _ => {}
    }

    (count, out_json)
}

#[inline(always)]
fn line_bounds_and_no(nl: &[usize], hay_len: usize, pos: usize) -> (usize, usize, usize) {
    let k = nl.partition_point(|&idx| idx < pos);
    let start = if k == 0 { 0 } else { nl[k - 1] + 1 };
    let end = nl.get(k).copied().unwrap_or(hay_len);
    let line_no = k + 1;
    (start, end, line_no)
}

fn emit_match(
    hay: &[u8],
    path: &PathBuf,
    s_abs: usize,
    _e_abs: usize,
    nl: &[usize],
    colorize: bool,
    count_only: bool,
    json_output: bool,
    out_json: &mut Vec<MatchJson>,
) {
    if count_only {
        return;
    }
    let (ls, le, ln) = line_bounds_and_no(nl, hay.len(), s_abs);
    let line = &hay[ls..le];

    if json_output {
        out_json.push(MatchJson {
            file: path.display().to_string(),
            line_number: ln,
            line: String::from_utf8_lossy(line).to_string(),
        });
    } else {
        if colorize {
            println!("{}:{}:{}", path.display(), ln, String::from_utf8_lossy(line).red().bold());
        } else {
            println!("{}:{}:{}", path.display(), ln, String::from_utf8_lossy(line));
        }
    }
}
