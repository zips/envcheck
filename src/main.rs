//! envcheck: compare a `.env` file with `.env.example` and report what is missing,
//! empty, duplicated or unexpected. It prints variable names only, never values.

use std::collections::BTreeSet;
use std::fmt::Write as _;
use std::process::ExitCode;
use std::{env, fs};

/// One `KEY=value` line.
#[derive(Debug, PartialEq)]
struct Entry {
    key: String,
    empty: bool,
    line: usize,
}

/// A parsed dotenv file.
#[derive(Debug, Default, PartialEq)]
struct EnvFile {
    entries: Vec<Entry>,
    /// Lines that are not blank, not comments and not `KEY=value`.
    bad_lines: Vec<(usize, String)>,
}

impl EnvFile {
    fn keys(&self) -> BTreeSet<&str> {
        self.entries.iter().map(|e| e.key.as_str()).collect()
    }

    /// Keys defined more than once, in the order they first repeat.
    fn duplicates(&self) -> Vec<&str> {
        let mut seen = BTreeSet::new();
        let mut repeated = Vec::new();
        for entry in &self.entries {
            if !seen.insert(entry.key.as_str()) && !repeated.contains(&entry.key.as_str()) {
                repeated.push(entry.key.as_str());
            }
        }
        repeated
    }

    /// Keys whose last definition has no value.
    fn empty_keys(&self) -> BTreeSet<&str> {
        let mut empty = BTreeSet::new();
        for entry in &self.entries {
            if entry.empty {
                empty.insert(entry.key.as_str());
            } else {
                empty.remove(entry.key.as_str());
            }
        }
        empty
    }
}

fn valid_key(key: &str) -> bool {
    let mut chars = key.chars();
    matches!(chars.next(), Some(c) if c.is_ascii_alphabetic() || c == '_')
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

/// A value is empty when nothing is left after removing quotes and a trailing comment.
fn is_empty_value(raw: &str) -> bool {
    let value = raw.trim();
    if value.starts_with('"') || value.starts_with('\'') {
        let quote = &value[..1];
        return value[1..].find(quote) == Some(0);
    }
    let without_comment = match value.find(" #") {
        Some(at) => &value[..at],
        None => value,
    };
    without_comment.trim().is_empty() || without_comment.starts_with('#')
}

fn parse(text: &str) -> EnvFile {
    let mut file = EnvFile::default();
    for (index, raw) in text.lines().enumerate() {
        let number = index + 1;
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let line = line.strip_prefix("export ").unwrap_or(line).trim_start();
        match line.split_once('=') {
            Some((key, value)) if valid_key(key.trim()) => file.entries.push(Entry {
                key: key.trim().to_string(),
                empty: is_empty_value(value),
                line: number,
            }),
            Some((key, _)) => file.bad_lines.push((
                number,
                format!("\"{}\" is not a valid variable name", key.trim()),
            )),
            None => file
                .bad_lines
                .push((number, "expected KEY=value".to_string())),
        }
    }
    file
}

/// Everything found by comparing the two files.
#[derive(Debug, Default, PartialEq)]
struct Report {
    missing: Vec<String>,
    empty: Vec<String>,
    extra: Vec<String>,
    duplicates: Vec<String>,
    bad_lines: Vec<(usize, String)>,
}

impl Report {
    /// Extras only count as a failure in strict mode.
    fn failed(&self, strict: bool) -> bool {
        !self.missing.is_empty()
            || !self.empty.is_empty()
            || !self.duplicates.is_empty()
            || !self.bad_lines.is_empty()
            || (strict && !self.extra.is_empty())
    }
}

fn compare(example: &EnvFile, actual: &EnvFile) -> Report {
    let wanted = example.keys();
    let have = actual.keys();
    let own = |keys: Vec<&str>| keys.into_iter().map(String::from).collect::<Vec<_>>();
    Report {
        missing: own(wanted.difference(&have).copied().collect()),
        // An empty value is only a problem for a variable the example asks for.
        empty: own(actual.empty_keys().intersection(&wanted).copied().collect()),
        extra: own(have.difference(&wanted).copied().collect()),
        duplicates: own(actual.duplicates()),
        bad_lines: actual.bad_lines.clone(),
    }
}

fn render(report: &Report, env_name: &str, example_name: &str, strict: bool) -> String {
    let mut out = String::new();
    let mut section = |title: String, items: &[String]| {
        if !items.is_empty() {
            let _ = writeln!(out, "{title}");
            for item in items {
                let _ = writeln!(out, "  {item}");
            }
        }
    };
    section(
        format!("Missing from {env_name} (listed in {example_name}):"),
        &report.missing,
    );
    section(format!("Present in {env_name} but empty:"), &report.empty);
    section(
        format!("Defined more than once in {env_name}:"),
        &report.duplicates,
    );
    let extra_title = if strict {
        format!("In {env_name} but not in {example_name}:")
    } else {
        format!("In {env_name} but not in {example_name} (not an error; add them to the example):")
    };
    section(extra_title, &report.extra);
    let bad: Vec<String> = report
        .bad_lines
        .iter()
        .map(|(line, why)| format!("line {line}: {why}"))
        .collect();
    section(format!("Lines in {env_name} that could not be read:"), &bad);
    if out.is_empty() {
        let _ = writeln!(out, "{env_name} matches {example_name}.");
    }
    out
}

const USAGE: &str = "usage: envcheck [--env FILE] [--example FILE] [--strict]

  --env FILE      the file to check (default .env)
  --example FILE  the file that lists what is required (default .env.example)
  --strict        also fail when --env has variables the example does not list

Exit code 0 means the files agree, 1 means something needs fixing, 2 means a file could not be read.
Only variable names are printed. Values are never shown.";

fn run(args: &[String]) -> (u8, String) {
    let (mut env_path, mut example_path, mut strict) =
        (".env".to_string(), ".env.example".to_string(), false);
    let mut iter = args.iter();
    while let Some(arg) = iter.next() {
        match arg.as_str() {
            "--strict" => strict = true,
            "--env" | "--example" => match iter.next() {
                Some(value) if arg == "--env" => env_path = value.clone(),
                Some(value) => example_path = value.clone(),
                None => return (2, format!("envcheck: {arg} needs a file name\n")),
            },
            "--version" => return (0, format!("{}\n", env!("CARGO_PKG_VERSION"))),
            "--help" | "-h" => return (0, format!("{USAGE}\n")),
            other => return (2, format!("envcheck: unknown option {other}\n\n{USAGE}\n")),
        }
    }
    let read =
        |path: &str| fs::read_to_string(path).map_err(|e| format!("envcheck: {path}: {e}\n"));
    let example = match read(&example_path) {
        Ok(text) => parse(&text),
        Err(message) => return (2, message),
    };
    let actual = match read(&env_path) {
        Ok(text) => parse(&text),
        Err(message) => return (2, message),
    };
    let report = compare(&example, &actual);
    (
        u8::from(report.failed(strict)),
        render(&report, &env_path, &example_path, strict),
    )
}

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    let (code, output) = run(&args);
    if code == 2 {
        eprint!("{output}");
    } else {
        print!("{output}");
    }
    ExitCode::from(code)
}

#[cfg(test)]
mod tests {
    use super::*;

    const EXAMPLE: &str = "# Database\nDATABASE_URL=postgres://localhost/app\nSECRET_KEY=\nPORT=3000\nexport MAIL_FROM=\"hello@example.com\"\n";

    fn keys(file: &EnvFile) -> Vec<&str> {
        file.entries.iter().map(|e| e.key.as_str()).collect()
    }

    #[test]
    fn parses_comments_export_quotes_and_spacing() {
        let file = parse("# note\n\nA=1\nexport B = two\n  C=\"three # not a comment\"\nD='x'\n");
        assert_eq!(keys(&file), ["A", "B", "C", "D"]);
        assert!(file.bad_lines.is_empty());
        assert_eq!(file.entries[1].line, 4);
    }

    #[test]
    fn recognises_empty_values() {
        for empty in ["", "   ", "\"\"", "''", "# set me", "  # set me"] {
            assert!(is_empty_value(empty), "{empty:?} should be empty");
        }
        for full in ["x", "\" \"", "'#'", "a # comment", "#fff"] {
            assert_eq!(is_empty_value(full), full == "#fff", "{full:?}");
        }
    }

    #[test]
    fn reports_lines_it_cannot_read() {
        let file = parse("GOOD=1\njust some words\n1BAD=x\nMY-KEY=y\n");
        assert_eq!(keys(&file), ["GOOD"]);
        let lines: Vec<usize> = file.bad_lines.iter().map(|(line, _)| *line).collect();
        assert_eq!(lines, [2, 3, 4]);
        assert!(file.bad_lines[0].1.contains("expected KEY=value"));
        assert!(file.bad_lines[2]
            .1
            .contains("\"MY-KEY\" is not a valid variable name"));
    }

    #[test]
    fn compares_missing_empty_extra_and_duplicates() {
        let actual =
            parse("DATABASE_URL=postgres://prod/app\nSECRET_KEY=\nDEBUG=1\nPORT=1\nPORT=2\n");
        let report = compare(&parse(EXAMPLE), &actual);
        assert_eq!(report.missing, ["MAIL_FROM"]);
        assert_eq!(report.empty, ["SECRET_KEY"]);
        assert_eq!(report.extra, ["DEBUG"]);
        assert_eq!(report.duplicates, ["PORT"]);
        assert!(report.failed(false));
    }

    #[test]
    fn a_later_value_fills_an_earlier_empty_one() {
        let actual = parse("SECRET_KEY=\nSECRET_KEY=abc\n");
        assert!(actual.empty_keys().is_empty());
        assert_eq!(actual.duplicates(), ["SECRET_KEY"]);
    }

    #[test]
    fn extras_fail_only_in_strict_mode() {
        let example = parse("A=1\n");
        let report = compare(&example, &parse("A=1\nB=2\n"));
        assert!(!report.failed(false));
        assert!(report.failed(true));
        assert!(!compare(&example, &parse("A=1\n")).failed(true));
    }

    #[test]
    fn output_names_variables_but_never_values() {
        let actual = parse("DATABASE_URL=postgres://user:hunter2@prod/app\nTOKEN=sk_live_123\n");
        let text = render(
            &compare(&parse(EXAMPLE), &actual),
            ".env",
            ".env.example",
            true,
        );
        assert!(text.contains(
            "Missing from .env (listed in .env.example):\n  MAIL_FROM\n  PORT\n  SECRET_KEY\n"
        ));
        assert!(text.contains("In .env but not in .env.example:\n  TOKEN\n"));
        assert!(!text.contains("hunter2") && !text.contains("sk_live"));
    }

    #[test]
    fn command_line_reads_files_and_sets_the_exit_code() {
        let dir = env::temp_dir().join(format!("envcheck-test-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let path = |name: &str| dir.join(name).to_string_lossy().into_owned();
        fs::write(path("example"), EXAMPLE).unwrap();
        fs::write(
            path("good"),
            "DATABASE_URL=x\nSECRET_KEY=y\nPORT=1\nMAIL_FROM=z\n",
        )
        .unwrap();
        fs::write(path("bad"), "DATABASE_URL=x\n").unwrap();
        let args = |env_file: &str| -> Vec<String> {
            ["--env", &path(env_file), "--example", &path("example")]
                .map(String::from)
                .to_vec()
        };

        let (code, output) = run(&args("good"));
        assert_eq!(code, 0);
        assert!(output.contains("matches"));
        assert_eq!(run(&args("bad")).0, 1);
        assert_eq!(run(&args("nope")).0, 2);
        assert_eq!(run(&["--wat".to_string()]).0, 2);
        assert_eq!(run(&["--env".to_string()]).0, 2);
        fs::remove_dir_all(&dir).unwrap();
    }
}
