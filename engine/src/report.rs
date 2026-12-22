//! Page furniture of a report: the header and footer of every page, and the
//! project details they show.
//!
//! Each of the six places (left, centre, right of header and footer) holds a
//! line of text with fields in braces: `{project}`, `{title}`, `{author}`,
//! `{date}`, `{file}`, `{page}` and `{pages}`.

use serde::{Deserialize, Serialize};

/// The fields, with what each one stands for.
pub const FIELDS: [(&str, &str); 7] = [
    ("{project}", "the project's name"),
    ("{title}", "the title (the file name when empty)"),
    ("{author}", "the author"),
    ("{date}", "today, or the fixed date"),
    ("{file}", "the file name"),
    ("{page}", "the page number"),
    ("{pages}", "the number of pages"),
];

const HEADER: [&str; 3] = ["{project}", "{title}", "{date}"];
const FOOTER: [&str; 3] = ["{author}", "{file}", "page {page} of {pages}"];

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Report {
    #[serde(skip_serializing_if = "String::is_empty")]
    pub project: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub title: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub author: String,
    /// The date shown; `None`: the day the page is shown or printed.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub date: Option<String>,
    /// Left, centre and right.
    #[serde(skip_serializing_if = "is_blank")]
    pub header: [String; 3],
    #[serde(skip_serializing_if = "is_blank")]
    pub footer: [String; 3],
    /// Switched off: the texts are kept but not shown.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub header_off: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub footer_off: bool,
}

fn is_blank(line: &[String; 3]) -> bool {
    line.iter().all(|s| s.trim().is_empty())
}

/// A stretch of a header or footer: text, or a number only the page knows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Piece {
    Text(String),
    Page,
    Pages,
}

impl Report {
    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }

    pub fn has_header(&self) -> bool {
        !self.header_off && !is_blank(&self.header)
    }

    pub fn has_footer(&self) -> bool {
        !self.footer_off && !is_blank(&self.footer)
    }

    /// The header line, if pages show one.
    pub fn shown_header(&self) -> Option<&[String; 3]> {
        self.has_header().then_some(&self.header)
    }

    pub fn shown_footer(&self) -> Option<&[String; 3]> {
        self.has_footer().then_some(&self.footer)
    }

    /// Switch the header on or off. An empty one gets the usual texts.
    pub fn show_header(&mut self, on: bool) {
        self.header_off = !on;
        if on && is_blank(&self.header) {
            self.header = HEADER.map(String::from);
        }
    }

    pub fn show_footer(&mut self, on: bool) {
        self.footer_off = !on;
        if on && is_blank(&self.footer) {
            self.footer = FOOTER.map(String::from);
        }
    }

    /// The usual layout: project, title and date above; author, file and
    /// "page n of m" below.
    pub fn standard_layout(&mut self) {
        self.header = HEADER.map(String::from);
        self.footer = FOOTER.map(String::from);
        self.header_off = false;
        self.footer_off = false;
    }

    /// `template` with its fields filled in; `file` is the worksheet's name.
    /// Unknown names in braces stay as typed.
    pub fn pieces(&self, template: &str, file: &str) -> Vec<Piece> {
        let mut out = Vec::new();
        let mut text = String::new();
        let mut rest = template;
        while let Some(at) = rest.find('{') {
            text.push_str(&rest[..at]);
            rest = &rest[at..];
            let Some((name, _)) = FIELDS.iter().find(|(f, _)| rest.starts_with(f)) else {
                text.push('{');
                rest = &rest[1..];
                continue;
            };
            rest = &rest[name.len()..];
            let number = match *name {
                "{project}" => {
                    text.push_str(&self.project);
                    continue;
                }
                "{title}" => {
                    let own = self.title.trim();
                    text.push_str(if own.is_empty() { file } else { own });
                    continue;
                }
                "{author}" => {
                    text.push_str(&self.author);
                    continue;
                }
                "{date}" => {
                    match &self.date {
                        Some(d) => text.push_str(d),
                        None => text.push_str(&crate::date::today()),
                    }
                    continue;
                }
                "{file}" => {
                    text.push_str(file);
                    continue;
                }
                "{page}" => Piece::Page,
                _ => Piece::Pages,
            };
            if !text.is_empty() {
                out.push(Piece::Text(std::mem::take(&mut text)));
            }
            out.push(number);
        }
        text.push_str(rest);
        if !text.is_empty() {
            out.push(Piece::Text(text));
        }
        out
    }

    /// `template` as the text of page `page` of `pages`.
    pub fn fill(&self, template: &str, file: &str, page: usize, pages: usize) -> String {
        self.pieces(template, file)
            .into_iter()
            .map(|p| match p {
                Piece::Text(t) => t,
                Piece::Page => page.to_string(),
                Piece::Pages => pages.to_string(),
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fields_are_filled_in() {
        let mut r = Report {
            project: "Tower A".into(),
            author: "N. N.".into(),
            date: Some("2026-12-22".into()),
            ..Report::default()
        };
        assert!(!r.has_header() && !r.is_default());
        r.standard_layout();
        let line = |r: &Report, t: &[String; 3]| t.clone().map(|t| r.fill(&t, "beam", 2, 3));
        assert_eq!(line(&r, &r.header), ["Tower A", "beam", "2026-12-22"]);
        assert_eq!(line(&r, &r.footer), ["N. N.", "beam", "page 2 of 3"]);
        r.title = "Beam B1".into();
        assert_eq!(r.fill("{title}", "beam", 1, 1), "Beam B1");
        // braces that are no field stay; a value is not read as a field
        r.project = "{page}".into();
        assert_eq!(r.fill("{x} {project} {", "f", 7, 9), "{x} {page} {");
        r.date = None;
        assert_eq!(r.fill("{date}", "f", 1, 1), crate::date::today());
    }

    #[test]
    fn switched_off_lines_keep_their_text() {
        let mut r = Report::default();
        r.show_header(true);
        assert!(r.has_header() && !r.has_footer());
        r.header[0] = "Mine".into();
        r.show_header(false);
        assert!(!r.has_header() && r.shown_header().is_none());
        let mut back: Report = serde_json::from_str(&serde_json::to_string(&r).unwrap()).unwrap();
        assert_eq!(back, r);
        back.show_header(true);
        assert_eq!(back.shown_header().unwrap()[0], "Mine");
    }

    #[test]
    fn plain_reports_are_not_saved() {
        let json = serde_json::to_string(&Report::default()).unwrap();
        assert_eq!(json, "{}");
        let mut r = Report::default();
        r.standard_layout();
        let back: Report = serde_json::from_str(&serde_json::to_string(&r).unwrap()).unwrap();
        assert_eq!(back, r);
    }
}
