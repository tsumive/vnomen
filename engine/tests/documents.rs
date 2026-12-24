//! The user guide and docs/SRS.md say what is true: every function has an
//! example that gives the result printed there, links lead somewhere, every
//! requirement names what shows it, and every change has its place.

use engine::Worksheet;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("..")
}

fn read(path: &str) -> String {
    let text = std::fs::read_to_string(root().join(path)).unwrap_or_else(|e| panic!("{path}: {e}"));
    text.replace("\r\n", "\n")
}

/// The cells of every table row, without the headings' lines.
fn rows(text: &str) -> Vec<Vec<&str>> {
    (text.lines())
        .filter(|l| l.starts_with("| ") && l.ends_with('|'))
        .map(|l| l.trim_matches('|').split(" | ").map(str::trim).collect())
        .collect()
}

/// What stands between backticks.
fn code(text: &str) -> Vec<&str> {
    text.split('`').skip(1).step_by(2).collect()
}

fn chapters() -> Vec<String> {
    let mut names: Vec<String> = (std::fs::read_dir(root().join("docs/manual")).unwrap())
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .filter(|n| n.ends_with(".md"))
        .collect();
    names.sort();
    names
}

#[test]
fn every_function_is_in_the_guide_with_a_true_example() {
    let text = read("docs/manual/functions.md");
    let mut found = BTreeSet::new();
    let mut wrong = Vec::new();
    for row in rows(&text).into_iter().filter(|r| r.len() == 4) {
        let ([example], [result]) = (&code(row[2])[..], &code(row[3])[..]) else {
            continue; // the heading
        };
        let names: Vec<&str> = (code(row[0]).iter())
            .map(|s| s.split('(').next().unwrap())
            .collect();
        for name in &names {
            assert!(
                example.contains(&format!("{name}(")),
                "the example of {name} does not use it"
            );
        }
        found.extend(names);
        let mut ws = Worksheet::from_script(example);
        ws.base_dir = Some(root().join("tests/guide"));
        let results = ws.recalculate();
        let last = results.last().unwrap();
        let shown = match (&last.symbolic, &last.display, &last.unit) {
            (Some(s), ..) => s.clone(),
            (_, Some(v), Some(u)) => format!("{v} {u}"),
            (_, Some(v), None) => v.clone(),
            _ => format!("{:?}", last.error),
        };
        if shown != *result {
            wrong.push(format!("{example} gives {shown}, not {result}"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    let all: BTreeSet<&str> = engine::builtins::BUILTINS.iter().map(|b| b.name).collect();
    assert_eq!(found, all, "functions of the guide and of the program");
}

/// The name of a heading in a link, as GitHub makes it.
fn anchor(heading: &str) -> String {
    (heading.to_lowercase().chars())
        .filter(|c| c.is_alphanumeric() || " -_".contains(*c))
        .map(|c| if c == ' ' { '-' } else { c })
        .collect()
}

fn anchors(path: &Path) -> Vec<String> {
    let text = std::fs::read_to_string(path).unwrap();
    (text.lines())
        .filter(|l| l.starts_with('#'))
        .map(|l| anchor(l.trim_start_matches('#').trim()))
        .collect()
}

#[test]
fn links_lead_somewhere() {
    let mut files: Vec<String> = (chapters().iter())
        .map(|c| format!("docs/manual/{c}"))
        .collect();
    files.extend(["README.md", "CHANGELOG.md"].map(String::from));
    files.extend(["SRS", "CLI", "FILE-FORMAT"].map(|f| format!("docs/{f}.md")));
    let mut wrong = Vec::new();
    let mut links = 0;
    for file in files {
        let text = read(&file);
        let here = root().join(&file);
        // links into the repository on GitHub are files here too
        let blob = "https://github.com/tsumive/vnomen/blob/main/";
        for part in text.split("](").skip(1) {
            let link = part.split(')').next().unwrap();
            let (link, base) = match link.strip_prefix(blob) {
                Some(path) => (path, root()),
                None => (link, here.parent().unwrap().to_path_buf()),
            };
            if link.contains("://") {
                continue;
            }
            links += 1;
            let (path, place) = link.split_once('#').unwrap_or((link, ""));
            let target = if path.is_empty() {
                here.clone()
            } else {
                base.join(path)
            };
            if !target.exists() || !place.is_empty() && !anchors(&target).contains(&place.into()) {
                wrong.push(format!("{file}: {link}"));
            }
        }
    }
    assert!(links > 100, "{links}");
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn every_chapter_is_in_the_guide() {
    let (guide, index) = (read("app/guide.rs"), read("docs/manual/index.md"));
    for file in chapters() {
        let name = file.trim_end_matches(".md");
        assert!(guide.contains(&format!("    \"{name}\",\n")), "{name}");
        assert!(
            name == "index" || index.contains(&format!("({file})")),
            "{name}"
        );
    }
}

/// Every test function of the program.
fn tests() -> BTreeSet<String> {
    fn walk(dir: &Path, out: &mut BTreeSet<String>) {
        for e in std::fs::read_dir(dir).unwrap() {
            let path = e.unwrap().path();
            if path.is_dir() {
                walk(&path, out);
            } else if path.extension().is_some_and(|x| x == "rs") {
                let text = std::fs::read_to_string(&path).unwrap();
                for part in text.split("#[test]").skip(1) {
                    if let Some((_, f)) = part.split_once("fn ") {
                        out.insert(f.split('(').next().unwrap().to_string());
                    }
                }
            }
        }
    }
    let mut out = BTreeSet::new();
    for dir in [
        "engine/src",
        "engine/tests",
        "cli/src",
        "cli/tests",
        "app/src",
    ] {
        walk(&root().join(dir), &mut out);
    }
    out
}

fn requirements(srs: &str) -> BTreeMap<String, String> {
    let mut all = BTreeMap::new();
    for row in rows(srs).into_iter().filter(|r| r.len() == 5) {
        if ["FR-", "NFR-", "CR-"].iter().any(|p| row[0].starts_with(p)) {
            let old = all.insert(row[0].to_string(), row[4].to_string());
            assert!(old.is_none(), "{} is there twice", row[0]);
            assert!(["High", "Medium", "Low"].contains(&row[2]), "{}", row[0]);
        }
    }
    all
}

#[test]
fn every_requirement_is_traced() {
    let srs = read("docs/SRS.md");
    let all = requirements(&srs);
    let lines = (srs.lines())
        .filter(|l| {
            ["| FR-", "| NFR-", "| CR-"]
                .iter()
                .any(|p| l.starts_with(p))
        })
        .count();
    assert_eq!(all.len(), lines, "a row with a cell too many or too few");
    let tests = tests();
    for (id, shown_by) in &all {
        let named = code(shown_by);
        let looked = ["Inspection", "Demonstration"]
            .iter()
            .any(|w| shown_by.contains(w));
        assert!(
            looked || !named.is_empty(),
            "{id} says nothing about what shows it"
        );
        for name in named {
            let there = match name.contains('/') {
                true => root().join(name).exists(),
                false => tests.contains(name),
            };
            assert!(there, "{id}: there is no {name}");
        }
    }
}

#[test]
fn every_change_has_its_place() {
    let plain = |s: &str| s.replace(['*', '`'], "");
    let (srs, log) = (read("docs/SRS.md"), read("CHANGELOG.md"));
    let known = requirements(&srs);
    // version, how the entry begins, requirements, place
    let places: Vec<Vec<&str>> = (rows(&srs).into_iter())
        .filter(|r| r.len() == 4 && r[0].starts_with(|c: char| c.is_ascii_digit()))
        .collect();
    for p in &places {
        for id in p[2].split(", ").filter(|id| *id != "–") {
            assert!(known.contains_key(id), "{}: there is no {id}", p[1]);
        }
        assert!(
            p[3].contains("](") || p[3].starts_with("nothing to describe:"),
            "{}",
            p[1]
        );
    }
    let (mut version, mut part) = ("", "");
    let mut used = BTreeSet::new();
    for line in log.lines() {
        if let Some(v) = line.strip_prefix("## ") {
            version = v.split(' ').next().unwrap();
        } else if let Some(p) = line.strip_prefix("### ") {
            part = p;
        } else if let Some(entry) = line.strip_prefix("- ") {
            if version == "0.2.0" {
                break;
            }
            if !["New", "Changed"].contains(&part) {
                continue;
            }
            let entry = plain(entry);
            let at =
                (places.iter()).position(|p| p[0] == version && entry.starts_with(&plain(p[1])));
            let at = at.unwrap_or_else(|| panic!("no place in docs/SRS.md, {version}: {entry}"));
            assert!(used.insert(at), "{version}: two entries begin like {entry}");
        }
    }
    assert_eq!(
        used.len(),
        places.len(),
        "a place for an entry that is gone"
    );
}
