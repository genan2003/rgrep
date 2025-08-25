use regex::RegexBuilder;
use std::{
    fs::File,
    io::{self, BufRead, BufReader},
    path::Path,
};

pub fn grep_reader<R: BufRead>(
    pattern: &str,
    reader: R,
    filename: Option<&str>,
    ignore_case: bool,
    use_regex: bool,
    invert: bool,
    count_only: bool,
    output: &mut dyn FnMut(&str),
) -> io::Result<()> {
    let matcher: Box<dyn Fn(&str) -> bool> = if use_regex {
        let re = RegexBuilder::new(pattern)
            .case_insensitive(ignore_case)
            .build()
            .unwrap();
        Box::new(move |line: &str| re.is_match(line))
    } else if ignore_case {
        let pat = pattern.to_lowercase();
        Box::new(move |line: &str| line.to_lowercase().contains(&pat))
    } else {
        let pat = pattern.to_string();
        Box::new(move |line: &str| line.contains(&pat))
    };

    let mut count = 0usize;
    for (i, line) in reader.lines().enumerate() {
        let line = line?;
        let matched = matcher(&line);
        if matched ^ invert {
            if count_only {
                count += 1;
            } else {
                let formatted = match filename {
                    Some(name) => format!("{name}:{}:{line}", i + 1),
                    None => format!("{}:{line}", i + 1),
                };
                output(&formatted);
            }
        }
    }
    if count_only {
        let formatted = match filename {
            Some(name) => format!("{name}:{count}"),
            None => format!("{count}"),
        };
        output(&formatted);
    }
    Ok(())
}

pub fn grep_path(
    pattern: &str,
    path: &Path,
    ignore_case: bool,
    use_regex: bool,
    invert: bool,
    count_only: bool,
    output: &mut dyn FnMut(&str),
) -> io::Result<()> {
    let file = File::open(path)?;
    let reader = BufReader::new(file);
    grep_reader(
        pattern,
        reader,
        path.to_str(),
        ignore_case,
        use_regex,
        invert,
        count_only,
        output,
    )
}
