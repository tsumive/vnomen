//! Formatting of text regions: bold, italic, underline, super/subscript, font
//! and size over ranges of characters, and alignment and line spacing per
//! paragraph. The text itself stays plain (`RegionKind::Text::text`);
//! paragraphs are its lines (split at `\n`).

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Script {
    #[default]
    Normal,
    Super,
    Sub,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TextAlign {
    #[default]
    Left,
    Center,
    Right,
    Justify,
}

fn is_false(b: &bool) -> bool {
    !*b
}
fn is_default<T: Default + PartialEq>(v: &T) -> bool {
    *v == T::default()
}
/// Default text font and size (typographic points), line spacing.
pub const DEFAULT_FONT: &str = "Plus Jakarta Sans";
pub const DEFAULT_SIZE: f32 = 12.0;
pub const DEFAULT_SPACING: f32 = 1.15;

fn is_default_spacing(v: &f32) -> bool {
    *v == DEFAULT_SPACING
}
fn default_spacing() -> f32 {
    DEFAULT_SPACING
}

/// Character formatting. `font: None` and `size: None` mean the defaults.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct TextStyle {
    #[serde(default, skip_serializing_if = "is_false")]
    pub bold: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    pub italic: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    pub underline: bool,
    #[serde(default, skip_serializing_if = "is_default")]
    pub script: Script,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub font: Option<String>,
    /// Font size in typographic points (1/72 in); `None`: 12 pt.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size: Option<f32>,
}

/// `style` over characters `start..end` (character indices into the text).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TextRun {
    pub start: usize,
    pub end: usize,
    #[serde(flatten)]
    pub style: TextStyle,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ParagraphStyle {
    #[serde(default, skip_serializing_if = "is_default")]
    pub align: TextAlign,
    /// Line spacing: 1, 1.15, 1.5, 2, 2.5 or 3 (× single).
    #[serde(
        default = "default_spacing",
        skip_serializing_if = "is_default_spacing"
    )]
    pub spacing: f32,
}

impl Default for ParagraphStyle {
    fn default() -> Self {
        Self {
            align: TextAlign::Left,
            spacing: DEFAULT_SPACING,
        }
    }
}

/// Formatting of one text region. Empty means plain text.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct TextFormat {
    /// Runs with non-default style, in order, not overlapping.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub runs: Vec<TextRun>,
    /// One entry per paragraph (missing ones are the default).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub paragraphs: Vec<ParagraphStyle>,
    /// Wrap width in points; `None`: lines are as long as they are written.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub width: Option<f32>,
}

impl TextFormat {
    pub fn is_plain(&self) -> bool {
        self.runs.is_empty()
            && self
                .paragraphs
                .iter()
                .all(|p| *p == ParagraphStyle::default())
            && self.width.is_none()
    }

    /// The style of every character of a text with `len` characters.
    pub fn char_styles(&self, len: usize) -> Vec<TextStyle> {
        let mut out = vec![TextStyle::default(); len];
        for run in &self.runs {
            for s in out.iter_mut().take(run.end.min(len)).skip(run.start) {
                *s = run.style.clone();
            }
        }
        out
    }

    /// Runs from per-character styles (default-styled stretches are left out).
    pub fn runs_from(styles: &[TextStyle]) -> Vec<TextRun> {
        let mut runs: Vec<TextRun> = Vec::new();
        for (i, s) in styles.iter().enumerate() {
            if *s == TextStyle::default() {
                continue;
            }
            match runs.last_mut() {
                Some(r) if r.end == i && r.style == *s => r.end = i + 1,
                _ => runs.push(TextRun {
                    start: i,
                    end: i + 1,
                    style: s.clone(),
                }),
            }
        }
        runs
    }

    pub fn paragraph(&self, k: usize) -> ParagraphStyle {
        self.paragraphs.get(k).copied().unwrap_or_default()
    }

    /// Paragraph styles for `n` paragraphs, trailing defaults dropped.
    pub fn set_paragraphs(&mut self, mut styles: Vec<ParagraphStyle>) {
        while styles.last() == Some(&ParagraphStyle::default()) {
            styles.pop();
        }
        self.paragraphs = styles;
    }
}

/// What new text regions start with: the formatting last chosen while
/// writing text in this worksheet (Plus Jakarta Sans, 12 pt, left, 1.15 in a
/// new worksheet).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct TextDefaults {
    pub font: String,
    pub size: f32,
    pub align: TextAlign,
    pub spacing: f32,
}

impl Default for TextDefaults {
    fn default() -> Self {
        Self {
            font: DEFAULT_FONT.into(),
            size: DEFAULT_SIZE,
            align: TextAlign::Left,
            spacing: DEFAULT_SPACING,
        }
    }
}

impl TextDefaults {
    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }

    /// Character style of new text.
    pub fn style(&self) -> TextStyle {
        TextStyle {
            font: Some(self.font.clone()).filter(|f| f != DEFAULT_FONT),
            size: Some(self.size).filter(|s| *s != DEFAULT_SIZE),
            ..Default::default()
        }
    }

    pub fn paragraph(&self) -> ParagraphStyle {
        ParagraphStyle {
            align: self.align,
            spacing: self.spacing,
        }
    }

    /// The format of a new text region holding `len` characters (one paragraph).
    pub fn format_for(&self, len: usize) -> TextFormat {
        let mut f = TextFormat {
            runs: TextFormat::runs_from(&vec![self.style(); len]),
            ..Default::default()
        };
        f.set_paragraphs(vec![self.paragraph()]);
        f
    }
}

fn escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// A text region as HTML: one `<p>` per paragraph, styled spans inside.
pub fn to_html(text: &str, format: &TextFormat) -> String {
    let chars: Vec<char> = text.chars().collect();
    let styles = format.char_styles(chars.len());
    let mut out = String::new();
    let mut start = 0;
    for (k, line) in text.split('\n').enumerate() {
        let n = line.chars().count();
        let p = format.paragraph(k);
        let align = match p.align {
            TextAlign::Left => "left",
            TextAlign::Center => "center",
            TextAlign::Right => "right",
            TextAlign::Justify => "justify",
        };
        out.push_str(&format!(
            "<p style=\"margin:0;font-family:'{DEFAULT_FONT}',sans-serif;font-size:{DEFAULT_SIZE}pt;text-align:{align};line-height:{}\">",
            1.25 * p.spacing
        ));
        let mut i = start;
        while i < start + n {
            let s = &styles[i];
            let mut j = i;
            while j < start + n && styles[j] == *s {
                j += 1;
            }
            let piece = escape(&chars[i..j].iter().collect::<String>());
            let mut css = String::new();
            if s.bold {
                css.push_str("font-weight:bold;");
            }
            if s.italic {
                css.push_str("font-style:italic;");
            }
            if s.underline {
                css.push_str("text-decoration:underline;");
            }
            if let Some(f) = &s.font {
                css.push_str(&format!("font-family:'{}';", escape(f)));
            }
            if let Some(sz) = s.size {
                css.push_str(&format!("font-size:{sz}pt;"));
            }
            let piece = match s.script {
                Script::Super => format!("<sup>{piece}</sup>"),
                Script::Sub => format!("<sub>{piece}</sub>"),
                Script::Normal => piece,
            };
            if css.is_empty() {
                out.push_str(&piece);
            } else {
                out.push_str(&format!("<span style=\"{css}\">{piece}</span>"));
            }
            i = j;
        }
        if n == 0 {
            out.push_str("<br>");
        }
        out.push_str("</p>");
        start += n + 1;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn runs_round_trip() {
        let bold = TextStyle {
            bold: true,
            ..Default::default()
        };
        let mut styles = vec![TextStyle::default(); 6];
        styles[1] = bold.clone();
        styles[2] = bold.clone();
        styles[4] = TextStyle {
            script: Script::Super,
            ..Default::default()
        };
        let runs = TextFormat::runs_from(&styles);
        assert_eq!(runs.len(), 2);
        assert_eq!((runs[0].start, runs[0].end), (1, 3));
        let f = TextFormat {
            runs,
            ..Default::default()
        };
        assert_eq!(f.char_styles(6), styles);
        let json = serde_json::to_string(&f).unwrap();
        assert_eq!(
            json,
            r#"{"runs":[{"start":1,"end":3,"bold":true},{"start":4,"end":5,"script":"super"}]}"#
        );
        assert!(TextFormat::default().is_plain());
    }

    #[test]
    fn html_paragraphs() {
        let f = TextFormat {
            runs: vec![TextRun {
                start: 0,
                end: 2,
                style: TextStyle {
                    italic: true,
                    ..Default::default()
                },
            }],
            paragraphs: vec![
                ParagraphStyle::default(),
                ParagraphStyle {
                    align: TextAlign::Center,
                    spacing: 2.0,
                },
            ],
            width: None,
        };
        let h = to_html("ab c\nm2", &f);
        assert!(
            h.contains("<span style=\"font-style:italic;\">ab</span> c</p>"),
            "{h}"
        );
        assert!(
            h.contains("text-align:center;line-height:2.5\">m2</p>"),
            "{h}"
        );
        let d = TextDefaults {
            font: "Georgia".into(),
            size: 14.0,
            ..Default::default()
        };
        let f = d.format_for(3);
        assert_eq!(f.runs.len(), 1);
        assert_eq!(f.runs[0].style.font.as_deref(), Some("Georgia"));
        assert!(TextDefaults::default().format_for(3).is_plain());
    }
}
