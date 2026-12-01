//! Justfiles in Browse: where their recipes are, and the command that runs one.

use std::ops::Range;
use std::path::Path;

use crate::config::ShellCommand;
use crate::terminal::launch::shell_quote;

/// The delimiters of just's strings that can span lines.
const MULTI_LINE: [&str; 3] = ["'''", "\"\"\"", "```"];

/// A recipe of a justfile.
#[derive(Clone, Debug, PartialEq)]
pub struct Recipe {
    pub name: String,
    /// The line of the recipe, from 0.
    pub line: usize,
    /// The name's byte range in the text, without `@`.
    pub range: Range<usize>,
}

/// Whether `path` is a justfile: its name, in any letter case, is `justfile` or `.justfile`.
pub fn is_justfile(path: &Path) -> bool {
    path.file_name()
        .and_then(|n| n.to_str())
        .is_some_and(|n| matches!(n.to_ascii_lowercase().as_str(), "justfile" | ".justfile"))
}

/// The recipes of a justfile, in line order: the lines at column 0 that start with `name` or
/// `@name` and whose first `:` outside quotes and brackets is not part of `:=`.
pub fn recipes(text: &str) -> Vec<Recipe> {
    let mut found = Vec::new();
    let mut open: Option<&str> = None;
    let mut offset = 0;
    for (line, raw) in text.split_inclusive('\n').enumerate() {
        let start = offset;
        offset += raw.len();
        let content = raw.trim_end_matches(['\n', '\r']);
        if let Some(delimiter) = open {
            if content.contains(delimiter) {
                open = None;
            }
            continue;
        }
        if content.is_empty() || content.starts_with([' ', '\t', '#']) {
            continue;
        }
        open = left_open(content);
        if let Some(name) = recipe_name(content) {
            found.push(Recipe {
                name: content[name.clone()].to_string(),
                line,
                range: start + name.start..start + name.end,
            });
        }
    }
    found
}

/// The delimiter of the multi-line string that `line` leaves open: a triple quote that starts
/// outside quotes and before a comment, with no closing one later on the line.
fn left_open(line: &str) -> Option<&'static str> {
    let bytes = line.as_bytes();
    let (mut i, mut quote) = (0, None);
    while i < bytes.len() {
        let b = bytes[i];
        match quote {
            Some(b'"') if b == b'\\' => i += 1,
            Some(q) if b == q => quote = None,
            Some(_) => {}
            None => {
                // A triple quote is ASCII, so `i + 3` is a character boundary.
                if let Some(d) = MULTI_LINE
                    .into_iter()
                    .find(|d| bytes[i..].starts_with(d.as_bytes()))
                {
                    match line[i + 3..].find(d) {
                        Some(n) => {
                            i += 3 + n + 3;
                            continue;
                        }
                        None => return Some(d),
                    }
                }
                match b {
                    b'\'' | b'"' | b'`' => quote = Some(b),
                    b'#' => return None,
                    _ => {}
                }
            }
        }
        i += 1;
    }
    None
}

/// The byte range of the recipe name when `line` is a recipe line.
fn recipe_name(line: &str) -> Option<Range<usize>> {
    let start = usize::from(line.starts_with('@'));
    let first = *line.as_bytes().get(start)?;
    if !(first.is_ascii_alphabetic() || first == b'_') {
        return None;
    }
    let end = line[start..]
        .find(|c: char| !(c.is_ascii_alphanumeric() || c == '_' || c == '-'))
        .map_or(line.len(), |n| start + n);
    let rest = &line.as_bytes()[end..];
    let (mut quote, mut escaped, mut depth) = (None, false, 0);
    for (i, &b) in rest.iter().enumerate() {
        match quote {
            Some(_) if escaped => escaped = false,
            Some(b'"') if b == b'\\' => escaped = true,
            Some(q) if b == q => quote = None,
            Some(_) => {}
            None => match b {
                b'\'' | b'"' | b'`' => quote = Some(b),
                b'(' | b'[' => depth += 1,
                b')' | b']' => depth -= 1,
                b'#' => return None,
                b':' if depth == 0 => {
                    return (rest.get(i + 1) != Some(&b'=')).then_some(start..end);
                }
                _ => {}
            },
        }
    }
    None
}

/// The command that runs `recipe` of `justfile` in a Terminal session of the project in `root`.
/// `None` when the justfile's path holds `'` or `\`: fish reads those inside single quotes too.
pub fn run_command(root: &Path, justfile: &Path, recipe: &str) -> Option<ShellCommand> {
    let path = justfile.strip_prefix(root).unwrap_or(justfile).to_str()?;
    if path.contains(['\'', '\\']) {
        return None;
    }
    Some(ShellCommand {
        name: format!("just {recipe}"),
        command: format!("just --justfile {} {recipe}", shell_quote(path)),
        icon: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn justfiles_are_named_justfile_in_any_case_or_dot_justfile() {
        for name in [
            "justfile",
            "Justfile",
            "JUSTFILE",
            ".justfile",
            "/p/sub/justfile",
        ] {
            assert!(is_justfile(Path::new(name)), "{name}");
        }
        for name in ["justfile.bak", "build.just", "my-justfile", "/p/justfile/x"] {
            assert!(!is_justfile(Path::new(name)), "{name}");
        }
    }

    /// The recipes as "name@line".
    fn found(text: &str) -> Vec<String> {
        recipes(text)
            .iter()
            .map(|r| format!("{}@{}", r.name, r.line))
            .collect()
    }

    #[test]
    fn recipe_lines_with_parameters_dependencies_and_marks() {
        let text = "\
#!/usr/bin/env just --justfile
# Build it
build target=\"debug\": clean
    cargo build {{target}}

@quiet:
    echo hi

[private]
_helper $arg *rest: (build \"x:y\") && after
    echo {{arg}}

release v=(env(\"V\") + \":x\") tag='a:b' t=`date +%H:%M`:
    echo {{v}}
dash-name:
";
        assert_eq!(
            found(text),
            [
                "build@2",
                "quiet@5",
                "_helper@9",
                "release@12",
                "dash-name@14"
            ]
        );
        for r in recipes(text) {
            assert_eq!(&text[r.range.clone()], r.name);
        }
    }

    #[test]
    fn assignments_settings_and_other_lines_are_not_recipes() {
        let text = "\
x := \"a\"
y:=\"b:c\"
export Z := \"c\"
alias b := build
set dotenv-load
set shell := [\"zsh\", \"-c\"]
import 'other.just'
mod tools
unexport W
# note: not a recipe
[group('x')]
os := if os() == \"macos\" {
  \"mac\"
} else {
  \"other\"
}
";
        assert_eq!(recipes(text), []);
    }

    #[test]
    fn bodies_and_multi_line_strings_are_skipped() {
        let text = "doc := '''\nnot: a recipe\n'''\ncmd := ```\n  also: not\n```\nbuild:\n    echo \"x: y\"\n\ttabbed: no\n\nafter: build\r\n";
        assert_eq!(found(text), ["build@6", "after@10"]);
    }

    #[test]
    fn triple_quotes_inside_strings_and_comments_open_no_string() {
        for first in [
            "q := \"'''\"",
            "fence := \"```\"",
            "x := \"a\" # don't use ''' here",
            "y := '''one line''' # and \"\"\"",
        ] {
            assert_eq!(found(&format!("{first}\nafter:\n")), ["after@1"], "{first}");
        }
        assert_eq!(found("build x=\"'''\":\nafter:\n"), ["build@0", "after@1"]);
    }

    #[test]
    fn the_command_names_the_justfile_from_the_project_folder() {
        let root = Path::new("/p");
        let c = run_command(root, Path::new("/p/justfile"), "build").unwrap();
        assert_eq!(c.command, "just --justfile justfile build");
        assert_eq!(c.name, "just build");
        assert_eq!(c.icon, None);
        let c = run_command(root, Path::new("/p/sub dir/justfile"), "test").unwrap();
        assert_eq!(c.command, "just --justfile 'sub dir/justfile' test");
        let c = run_command(root, Path::new("/other/justfile"), "x").unwrap();
        assert_eq!(c.command, "just --justfile /other/justfile x");
        assert_eq!(run_command(root, Path::new("/p/it's/justfile"), "x"), None);
        assert_eq!(run_command(root, Path::new("/p/a\\b/justfile"), "x"), None);
    }
}
