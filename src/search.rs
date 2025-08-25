use std::{
    fs::File,
    io::{self, BufRead, BufReader},
    path::Path,
};

pub fn grep_reader<R: BufRead>(
    pattern: &str,
    reader: R,
    filename: Option<&str>,
    output: &mut dyn FnMut(&str),
) -> io::Result<()> {
    for (i, line) in reader.lines().enumerate() {
        let line = line?;
        if line.contains(pattern) {
            let formatted = match filename {
                Some(name) => format!("{name}:{}:{line}", i + 1),
                None => format!("{}:{line}", i + 1),
            };
            output(&formatted);
        }
    }

    Ok(())
}

pub fn grep_path(pattern: &str, path: &Path, output: &mut dyn FnMut(&str)) -> io::Result<()> {
    let file = File::open(path)?;
    let reader = BufReader::new(file);
    grep_reader(pattern, reader, path.to_str(), output)
}
