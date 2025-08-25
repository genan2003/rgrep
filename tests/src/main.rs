use assert_cmd::Command;

#[test]
fn find_a_match_in_file() {
    let mut cmd = Command::cargo_bin("rgrep").unwrap();
    cmd.arg("tests/data/sample.txt").assert().succes().stdout("tests/data/sample.txt:2:foo bar\n");
}

#[test]
fn no_match_produces_no_output() {
    let mut cmd = Command::cargo_bin("rgrep").unwrap();
    cmd.arg("nomatch").arg("tests/data/sample.txt").assert().success()stdout("");
}

