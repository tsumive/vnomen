//! Word document (.docx) export.
//!
//! The page becomes a flow of paragraphs, top to bottom: a region alone on
//! its line is a paragraph, indented to where it sits; regions side by side
//! become a table without borders, those below each other in one of its columns. Formulas are Office Math equations
//! (editable in Word), with their results; text keeps its formatting;
//! pictures and plots are PNG images. Regions in folded sections are left
//! out. Page size and margins carry over.
//!
//! The .docx file is a zip of XML parts, written here without compression
//! (Word, LibreOffice and Google Docs all read that).

use crate::mathbox;
use crate::page::PX_PER_MM;
use crate::plot;
use crate::report::Piece;
use crate::richtext::{Script, TextAlign, TextFormat, TextStyle};
use crate::table::{CellView, TableSpec};
use crate::worksheet::{Region, RegionKind, RegionResult, Worksheet, region_height};
use std::collections::HashMap;
use std::fmt::Write;

/// Turns an SVG (with its size on the page, in page units) into PNG bytes.
/// Plots and SVG pictures go through it; `None` leaves the picture out.
pub type SvgToPng<'a> = &'a dyn Fn(&str, f32, f32) -> Option<Vec<u8>>;

/// Twips (1/20 pt) per page unit (1/96 in).
const TWIPS: f32 = 15.0;
/// English Metric Units per page unit.
const EMU: f32 = 9525.0;

/// The worksheet as a .docx file.
pub fn to_docx(
    ws: &Worksheet,
    results: &[RegionResult],
    title: &str,
    svg_to_png: SvgToPng,
) -> Vec<u8> {
    let mut doc = Doc {
        media: Vec::new(),
        body: String::new(),
        svg_to_png,
        content_width: ws.page.content_pt().0,
    };
    let results: HashMap<u64, &RegionResult> = results.iter().map(|r| (r.id, r)).collect();
    let shown = ws
        .regions
        .iter()
        .filter(|r| !ws.section_at(r.y).is_some_and(|i| ws.sections[i].collapsed))
        .collect();
    let mut prev_bottom = 0.0;
    for line in arrange(shown, &results) {
        // the space above, as on the page; region heights are estimates (wrapped
        // text is taller than its line count says), so large gaps are capped
        let gap = gap_twips(line.top - prev_bottom);
        prev_bottom = line.bottom;
        if let [column] = &line.columns[..] {
            doc.column(column, &results, gap, 0.0);
        } else {
            doc.table(&line, &results, gap);
        }
    }
    doc.section(ws);
    let furniture = [
        ("header", "hdr", ws.report.has_header(), &ws.report.header),
        ("footer", "ftr", ws.report.has_footer(), &ws.report.footer),
    ];
    let mut content_types = CONTENT_TYPES.to_string();
    for (part, _, _, _) in furniture.iter().filter(|f| f.2) {
        let entry = format!(
            r#"<Override PartName="/word/{part}1.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.{part}+xml"/></Types>"#
        );
        content_types = content_types.replace("</Types>", &entry);
    }

    let mut files: Vec<(String, Vec<u8>)> = vec![
        ("[Content_Types].xml".into(), content_types.into_bytes()),
        ("_rels/.rels".into(), ROOT_RELS.into()),
        ("docProps/core.xml".into(), core(ws, title).into_bytes()),
        ("word/document.xml".into(), document(&doc.body).into_bytes()),
        ("word/styles.xml".into(), styles(ws).into_bytes()),
        ("word/settings.xml".into(), SETTINGS.into()),
        (
            "word/_rels/document.xml.rels".into(),
            doc.rels(ws).into_bytes(),
        ),
    ];
    for (part, tag, _, line) in furniture.iter().filter(|f| f.2) {
        files.push((
            format!("word/{part}1.xml"),
            page_line(ws, tag, line, title).into_bytes(),
        ));
    }
    for (k, bytes) in doc.media.into_iter().enumerate() {
        let ext = if bytes.starts_with(&[0xFF, 0xD8]) {
            "jpeg"
        } else {
            "png"
        };
        files.push((format!("word/media/image{}.{ext}", k + 1), bytes));
    }
    zip(&files)
}

/// Space between regions, in twips.
fn gap_twips(gap: f32) -> u32 {
    (gap * TWIPS).clamp(60.0, 300.0) as u32
}

/// A region on the page. Its bottom is an estimate, its width at least this.
#[derive(Clone, Copy)]
struct Placed<'a> {
    region: &'a Region,
    width: f32,
    bottom: f32,
}

impl Placed<'_> {
    fn over(&self, other: &Placed) -> bool {
        let (a, b) = (self.region.x, other.region.x);
        a < b + other.width && b < a + self.width
    }

    /// Does `other` start lower, not just a little beside?
    fn above(&self, other: &Placed) -> bool {
        other.region.y > self.region.y + 5.0
    }
}

/// Regions side by side; those below each other are one column.
struct Line<'a> {
    top: f32,
    bottom: f32,
    /// From left to right, each from top to bottom.
    columns: Vec<Vec<Placed<'a>>>,
}

fn least_width(kind: &RegionKind) -> f32 {
    match kind {
        RegionKind::Math { .. } => 40.0,
        RegionKind::Text { text, format } => format.width.unwrap_or_else(|| {
            let longest = text.lines().map(|l| l.chars().count()).max();
            longest.unwrap_or(0) as f32 * 6.0
        }),
        RegionKind::Plot(p) => p.width,
        RegionKind::Image(p) => p.width,
        RegionKind::Table(t) => t.width(),
    }
    .max(20.0)
}

/// The regions as lines: one joins the line when it starts above the line's bottom.
fn arrange<'a>(mut shown: Vec<&'a Region>, results: &HashMap<u64, &RegionResult>) -> Vec<Line<'a>> {
    shown.sort_by(|a, b| a.y.total_cmp(&b.y).then(a.x.total_cmp(&b.x)));
    let mut placed: Vec<Placed> = (shown.into_iter())
        .map(|region| Placed {
            region,
            width: least_width(&region.kind),
            bottom: region.y + region_height(&region.kind, results.get(&region.id).copied()),
        })
        .collect();
    // an estimate can be too tall, but regions do not cover each other: one ends
    // where the next one below it starts
    for i in 0..placed.len() {
        let me = placed[i];
        let below = (placed[i + 1..].iter()).find(|r| me.above(r) && me.over(r));
        if let Some(below) = below {
            placed[i].bottom = me.bottom.min(below.region.y);
        }
    }
    let mut lines: Vec<Line> = Vec::new();
    for p in placed {
        match lines.last_mut() {
            Some(line) if p.region.y < line.bottom - 5.0 => {
                line.bottom = line.bottom.max(p.bottom);
                line.columns[0].push(p);
            }
            _ => lines.push(Line {
                top: p.region.y,
                bottom: p.bottom,
                columns: vec![vec![p]],
            }),
        }
    }
    for line in &mut lines {
        let mut all = std::mem::take(&mut line.columns).concat();
        all.sort_by(|a, b| a.region.x.total_cmp(&b.region.x));
        for p in all {
            let column = line.columns.iter_mut().find(|c| {
                c.iter().any(|q| q.over(&p)) && c.iter().all(|q| q.above(&p) || p.above(q))
            });
            match column {
                Some(c) => c.push(p),
                None => line.columns.push(vec![p]),
            }
        }
        for c in &mut line.columns {
            c.sort_by(|a, b| a.region.y.total_cmp(&b.region.y));
        }
    }
    lines
}

/// The left edge of a column.
fn left_of(column: &[Placed]) -> f32 {
    (column.iter().map(|p| p.region.x)).fold(f32::INFINITY, f32::min)
}

struct Doc<'a> {
    /// Picture files, in order: `rIdImg1` is the first.
    media: Vec<Vec<u8>>,
    body: String,
    svg_to_png: SvgToPng<'a>,
    content_width: f32,
}

impl Doc<'_> {
    /// One region as paragraphs, `gap` twips below what is above it.
    fn region(&mut self, r: &Region, result: Option<&RegionResult>, gap: u32, indent: f32) {
        let ppr = |extra: &str| {
            format!(
                r#"<w:pPr><w:spacing w:before="{gap}" w:after="0"/><w:ind w:left="{}"/>{extra}</w:pPr>"#,
                (indent * TWIPS) as u32
            )
        };
        let mut out = String::new();
        match &r.kind {
            RegionKind::Math { source } => {
                let laid = mathbox::region(source, result, r.fsa);
                match &laid.math {
                    Some(m) => {
                        let _ = write!(
                            out,
                            r#"<w:p>{}<m:oMathPara><m:oMathParaPr><m:jc m:val="left"/></m:oMathParaPr><m:oMath>{}</m:oMath></m:oMathPara></w:p>"#,
                            ppr(""),
                            mathbox::to_omml(m)
                        );
                    }
                    None => {
                        let _ = write!(
                            out,
                            r#"<w:p>{}<w:r><w:rPr><w:rFonts w:ascii="Consolas" w:hAnsi="Consolas"/></w:rPr><w:t xml:space="preserve">{}</w:t></w:r></w:p>"#,
                            ppr(""),
                            esc(source)
                        );
                    }
                }
                if let Some(e) = &laid.error {
                    let _ = write!(
                        out,
                        r#"<w:p><w:pPr><w:spacing w:before="0" w:after="0"/><w:ind w:left="{}"/></w:pPr><w:r><w:rPr><w:color w:val="C62828"/><w:sz w:val="18"/></w:rPr><w:t xml:space="preserve">⚠ {}</w:t></w:r></w:p>"#,
                        (indent * TWIPS) as u32,
                        esc(e)
                    );
                }
            }
            RegionKind::Text { text, format } => {
                for (k, para) in paragraphs(text, format).into_iter().enumerate() {
                    let style = format.paragraph(k);
                    let jc = match style.align {
                        TextAlign::Left => "left",
                        TextAlign::Center => "center",
                        TextAlign::Right => "right",
                        TextAlign::Justify => "both",
                    };
                    let before = if k == 0 { gap } else { 0 };
                    let p = format!(
                        r#"<w:pPr><w:spacing w:before="{before}" w:after="0" w:line="{}" w:lineRule="auto"/><w:ind w:left="{}"/><w:jc w:val="{jc}"/></w:pPr>"#,
                        (style.spacing * 240.0) as u32,
                        (indent * TWIPS) as u32
                    );
                    let _ = write!(out, "<w:p>{p}");
                    for (s, style) in para {
                        let _ = write!(
                            out,
                            "<w:r>{}<w:t xml:space=\"preserve\">{}</w:t></w:r>",
                            run_props(&style),
                            esc(&s)
                        );
                    }
                    out += "</w:p>";
                }
            }
            RegionKind::Table(t) => out += &word_table(t, result, gap, indent),
            RegionKind::Image(p) => {
                let png = match p.format.as_str() {
                    "svg" => String::from_utf8(p.bytes())
                        .ok()
                        .and_then(|svg| (self.svg_to_png)(&svg, p.width, p.height)),
                    _ => Some(p.bytes()),
                };
                out += &self.picture(png, p.width, p.height, &ppr(""));
            }
            RegionKind::Plot(spec) => {
                let png = result.and_then(|r| r.plot.as_ref()).and_then(|data| {
                    let svg = plot::to_svg(spec, data);
                    (self.svg_to_png)(&svg, spec.width.max(120.0), spec.height.max(90.0))
                });
                out += &self.picture(png, spec.width.max(120.0), spec.height.max(90.0), &ppr(""));
            }
        }
        self.body += &out;
    }

    /// A paragraph holding one picture (or a note, without the picture).
    fn picture(&mut self, png: Option<Vec<u8>>, w: f32, h: f32, ppr: &str) -> String {
        let Some(bytes) = png.filter(|b| !b.is_empty()) else {
            return format!(
                r#"<w:p>{ppr}<w:r><w:rPr><w:i/><w:color w:val="808080"/></w:rPr><w:t>(picture)</w:t></w:r></w:p>"#
            );
        };
        self.media.push(bytes);
        let n = self.media.len();
        let scale = (self.content_width / w.max(1.0)).min(1.0);
        let (cx, cy) = ((w * scale * EMU) as u64, (h * scale * EMU) as u64);
        format!(
            r#"<w:p>{ppr}<w:r><w:drawing><wp:inline distT="0" distB="0" distL="0" distR="0"><wp:extent cx="{cx}" cy="{cy}"/><wp:docPr id="{n}" name="Picture {n}"/><a:graphic xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main"><a:graphicData uri="http://schemas.openxmlformats.org/drawingml/2006/picture"><pic:pic xmlns:pic="http://schemas.openxmlformats.org/drawingml/2006/picture"><pic:nvPicPr><pic:cNvPr id="{n}" name="image{n}"/><pic:cNvPicPr/></pic:nvPicPr><pic:blipFill><a:blip r:embed="rIdImg{n}"/><a:stretch><a:fillRect/></a:stretch></pic:blipFill><pic:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="{cx}" cy="{cy}"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom></pic:spPr></pic:pic></a:graphicData></a:graphic></wp:inline></w:drawing></w:r></w:p>"#
        )
    }

    /// Regions below each other, indented to where they are right of `left`; the
    /// first one `gap` twips down.
    fn column(
        &mut self,
        column: &[Placed],
        results: &HashMap<u64, &RegionResult>,
        mut gap: u32,
        left: f32,
    ) {
        for (k, p) in column.iter().enumerate() {
            if k > 0 {
                gap = gap_twips(p.region.y - column[k - 1].bottom);
            }
            let result = results.get(&p.region.id).copied();
            self.region(p.region, result, gap, p.region.x - left);
        }
    }

    /// Regions side by side: a table without borders.
    fn table(&mut self, line: &Line, results: &HashMap<u64, &RegionResult>, gap: u32) {
        let mut edges: Vec<f32> = line.columns.iter().map(|c| left_of(c)).collect();
        let (left, last) = (edges[0], edges[edges.len() - 1]);
        edges.push(self.content_width.max(last + 100.0));
        let widths: Vec<u32> = edges
            .windows(2)
            .map(|w| ((w[1] - w[0]).max(20.0) * TWIPS) as u32)
            .collect();
        if gap > 0 {
            let _ = write!(
                self.body,
                r#"<w:p><w:pPr><w:spacing w:before="0" w:after="0" w:line="{}" w:lineRule="exact"/></w:pPr></w:p>"#,
                gap.max(20)
            );
        }
        let _ = write!(
            self.body,
            r#"<w:tbl><w:tblPr><w:tblW w:w="0" w:type="auto"/><w:tblInd w:w="{}" w:type="dxa"/><w:tblBorders><w:top w:val="nil"/><w:left w:val="nil"/><w:bottom w:val="nil"/><w:right w:val="nil"/><w:insideH w:val="nil"/><w:insideV w:val="nil"/></w:tblBorders><w:tblLayout w:type="fixed"/><w:tblCellMar><w:left w:w="0" w:type="dxa"/><w:right w:w="0" w:type="dxa"/></w:tblCellMar><w:tblLook w:val="0000"/></w:tblPr><w:tblGrid>"#,
            (left * TWIPS) as u32
        );
        for w in &widths {
            let _ = write!(self.body, r#"<w:gridCol w:w="{w}"/>"#);
        }
        self.body += "</w:tblGrid><w:tr>";
        for (c, w) in line.columns.iter().zip(&widths) {
            let _ = write!(
                self.body,
                r#"<w:tc><w:tcPr><w:tcW w:w="{w}" w:type="dxa"/></w:tcPr>"#
            );
            let before = self.body.len();
            // as far down as on the page
            let down = ((c[0].region.y - line.top) * TWIPS) as u32;
            self.column(c, results, down, left_of(c));
            // a cell of the layout must end with a paragraph
            if self.body.len() == before || self.body.ends_with("</w:tbl>") {
                self.body += "<w:p/>";
            }
            self.body += "</w:tc>";
        }
        self.body += "</w:tr></w:tbl>";
    }

    /// Page size and margins (the last element of the body).
    fn section(&mut self, ws: &Worksheet) {
        let (w, h) = ws.page.paper_pt();
        let m = ws.page.margins;
        let tw = |mm: f32| (mm * PX_PER_MM * TWIPS) as u32;
        let orient = if ws.page.landscape {
            r#" w:orient="landscape""#
        } else {
            ""
        };
        let mut parts = String::new();
        for (part, on) in [
            ("header", ws.report.has_header()),
            ("footer", ws.report.has_footer()),
        ] {
            if on {
                let _ = write!(
                    parts,
                    r#"<w:{part}Reference w:type="default" r:id="rId_{part}"/>"#
                );
            }
        }
        // the line sits in the middle of its margin (it is about 16 points tall)
        let from_edge = |mm: f32| ((mm * PX_PER_MM / 2.0 - 8.0).max(0.0) * TWIPS) as u32;
        let _ = write!(
            self.body,
            r#"<w:sectPr>{parts}<w:pgSz w:w="{}" w:h="{}"{orient}/><w:pgMar w:top="{}" w:right="{}" w:bottom="{}" w:left="{}" w:header="{}" w:footer="{}" w:gutter="0"/></w:sectPr>"#,
            (w * TWIPS) as u32,
            (h * TWIPS) as u32,
            tw(m.top),
            tw(m.right),
            tw(m.bottom),
            tw(m.left),
            from_edge(m.top),
            from_edge(m.bottom)
        );
    }

    fn rels(&self, ws: &Worksheet) -> String {
        let mut s = String::from(
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rIdStyles" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles" Target="styles.xml"/><Relationship Id="rIdSettings" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/settings" Target="settings.xml"/>"#,
        );
        for (k, bytes) in self.media.iter().enumerate() {
            let ext = if bytes.starts_with(&[0xFF, 0xD8]) {
                "jpeg"
            } else {
                "png"
            };
            let _ = write!(
                s,
                r#"<Relationship Id="rIdImg{n}" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/image" Target="media/image{n}.{ext}"/>"#,
                n = k + 1
            );
        }
        for (part, on) in [
            ("header", ws.report.has_header()),
            ("footer", ws.report.has_footer()),
        ] {
            if on {
                let _ = write!(
                    s,
                    r#"<Relationship Id="rId_{part}" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/{part}" Target="{part}1.xml"/>"#
                );
            }
        }
        s + "</Relationships>"
    }
}

/// A table region: a real Word table, its heading rows repeated on each page.
fn word_table(t: &TableSpec, result: Option<&RegionResult>, gap: u32, indent: f32) -> String {
    // the space above, which also keeps two tables in a row apart
    let mut s = format!(
        r#"<w:p><w:pPr><w:spacing w:before="0" w:after="0" w:line="{}" w:lineRule="exact"/></w:pPr></w:p>"#,
        gap.max(20)
    );
    let mut borders = String::new();
    for side in ["top", "left", "bottom", "right", "insideH", "insideV"] {
        borders += &if t.borders {
            format!(r#"<w:{side} w:val="single" w:sz="4" w:space="0" w:color="999999"/>"#)
        } else {
            format!(r#"<w:{side} w:val="nil"/>"#)
        };
    }
    let tw = |w: f32| (w * TWIPS) as u32;
    let _ = write!(
        s,
        r#"<w:tbl><w:tblPr><w:tblW w:w="{}" w:type="dxa"/><w:tblInd w:w="{}" w:type="dxa"/><w:tblBorders>{borders}</w:tblBorders><w:tblLayout w:type="fixed"/><w:tblCellMar><w:top w:w="40" w:type="dxa"/><w:left w:w="85" w:type="dxa"/><w:bottom w:w="40" w:type="dxa"/><w:right w:w="85" w:type="dxa"/></w:tblCellMar><w:tblLook w:val="0000"/></w:tblPr><w:tblGrid>"#,
        tw(t.width()),
        tw(indent)
    );
    for c in &t.columns {
        let _ = write!(s, r#"<w:gridCol w:w="{}"/>"#, tw(c.width));
    }
    s += "</w:tblGrid>";
    for r in 0..t.rows() {
        let head = r < t.header_rows;
        s += "<w:tr><w:trPr><w:cantSplit/>";
        if head {
            s += "<w:tblHeader/>";
        }
        s += "</w:trPr>";
        for (c, column) in t.columns.iter().enumerate() {
            let fill = if head {
                r#"<w:shd w:val="clear" w:color="auto" w:fill="F0F2F5"/>"#
            } else {
                ""
            };
            let _ = write!(
                s,
                r#"<w:tc><w:tcPr><w:tcW w:w="{}" w:type="dxa"/>{fill}<w:vAlign w:val="center"/></w:tcPr><w:p><w:pPr><w:spacing w:before="0" w:after="0"/><w:jc w:val="{}"/></w:pPr>"#,
                tw(column.width),
                column.align.name()
            );
            let text = |s: &mut String, props: &str, text: &str| {
                for (k, line) in text.split('\n').enumerate() {
                    let br = if k > 0 { "<w:br/>" } else { "" };
                    let _ = write!(
                        s,
                        r#"<w:r><w:rPr>{props}</w:rPr>{br}<w:t xml:space="preserve">{}</w:t></w:r>"#,
                        esc(line)
                    );
                }
            };
            match t.view(r, c, result) {
                CellView::Text(line) => text(&mut s, if head { "<w:b/>" } else { "" }, line),
                CellView::Error(e) => {
                    text(&mut s, r#"<w:color w:val="C62828"/>"#, &format!("⚠ {e}"))
                }
                CellView::Answer(a) => {
                    // an equation alone in its paragraph has its own alignment
                    let _ = write!(
                        s,
                        r#"<m:oMathPara><m:oMathParaPr><m:jc m:val="{}"/></m:oMathParaPr><m:oMath>{}</m:oMath></m:oMathPara>"#,
                        column.align.name(),
                        mathbox::to_omml(&mathbox::answer(a))
                    );
                }
            }
            s += "</w:p></w:tc>";
        }
        s += "</w:tr>";
    }
    s + "</w:tbl>"
}

/// `word/header1.xml` or `word/footer1.xml` (`tag` is `hdr` or `ftr`): one
/// line with left, centre and right parts, and a thin rule towards the text.
fn page_line(ws: &Worksheet, tag: &str, line: &[String; 3], file: &str) -> String {
    let w = ws.page.content_pt().0 * TWIPS;
    let side = if tag == "hdr" { "bottom" } else { "top" };
    let run = |inner: &str| {
        format!(r#"<w:r><w:rPr><w:color w:val="555555"/><w:sz w:val="17"/></w:rPr>{inner}</w:r>"#)
    };
    let field = |name: &str| {
        // a field: Word works out the number (the 1 is what shows until it does)
        [
            r#"<w:fldChar w:fldCharType="begin"/>"#.to_string(),
            format!(r#"<w:instrText xml:space="preserve"> {name} </w:instrText>"#),
            r#"<w:fldChar w:fldCharType="separate"/>"#.to_string(),
            "<w:t>1</w:t>".to_string(),
            r#"<w:fldChar w:fldCharType="end"/>"#.to_string(),
        ]
        .iter()
        .map(|x| run(x))
        .collect::<String>()
    };
    let mut body = String::new();
    for (k, template) in line.iter().enumerate() {
        if k > 0 {
            body += &run("<w:tab/>");
        }
        for piece in ws.report.pieces(template, file) {
            body += &match piece {
                Piece::Text(t) => run(&format!(r#"<w:t xml:space="preserve">{}</w:t>"#, esc(&t))),
                Piece::Page => field("PAGE"),
                Piece::Pages => field("NUMPAGES"),
            };
        }
    }
    format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:{tag} xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:p><w:pPr><w:pBdr><w:{side} w:val="single" w:sz="4" w:space="2" w:color="BBBBBB"/></w:pBdr><w:tabs><w:tab w:val="center" w:pos="{}"/><w:tab w:val="right" w:pos="{}"/></w:tabs><w:spacing w:before="0" w:after="0"/></w:pPr>{body}</w:p></w:{tag}>"#,
        (w / 2.0) as u32,
        w as u32
    )
}

/// The text's paragraphs (its lines), each as runs of equal style.
fn paragraphs(text: &str, format: &TextFormat) -> Vec<Vec<(String, TextStyle)>> {
    let chars: Vec<char> = text.chars().collect();
    let styles = format.char_styles(chars.len());
    let mut out = vec![Vec::new()];
    for (c, s) in chars.into_iter().zip(styles) {
        if c == '\n' {
            out.push(Vec::new());
            continue;
        }
        let para: &mut Vec<(String, TextStyle)> = out.last_mut().expect("one paragraph");
        match para.last_mut() {
            Some((t, style)) if *style == s => t.push(c),
            _ => para.push((c.to_string(), s)),
        }
    }
    out
}

fn run_props(s: &TextStyle) -> String {
    let mut p = String::new();
    if let Some(f) = &s.font {
        let _ = write!(
            p,
            r#"<w:rFonts w:ascii="{0}" w:hAnsi="{0}" w:cs="{0}"/>"#,
            esc(f)
        );
    }
    if s.bold {
        p += "<w:b/>";
    }
    if s.italic {
        p += "<w:i/>";
    }
    if s.underline {
        p += r#"<w:u w:val="single"/>"#;
    }
    if let Some(size) = s.size {
        let _ = write!(
            p,
            r#"<w:sz w:val="{0}"/><w:szCs w:val="{0}"/>"#,
            (size * 2.0).round() as u32
        );
    }
    match s.script {
        Script::Normal => {}
        Script::Super => p += r#"<w:vertAlign w:val="superscript"/>"#,
        Script::Sub => p += r#"<w:vertAlign w:val="subscript"/>"#,
    }
    if p.is_empty() {
        p
    } else {
        format!("<w:rPr>{p}</w:rPr>")
    }
}

fn esc(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn document(body: &str) -> String {
    format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:m="http://schemas.openxmlformats.org/officeDocument/2006/math" xmlns:wp="http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing"><w:body>{body}</w:body></w:document>"#
    )
}

fn styles(ws: &Worksheet) -> String {
    let d = &ws.text_default;
    format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:styles xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:docDefaults><w:rPrDefault><w:rPr><w:rFonts w:ascii="{f}" w:hAnsi="{f}" w:cs="{f}" w:eastAsia="{f}"/><w:sz w:val="{s}"/><w:szCs w:val="{s}"/><w:lang w:val="en-US"/></w:rPr></w:rPrDefault><w:pPrDefault><w:pPr><w:spacing w:after="0" w:line="240" w:lineRule="auto"/></w:pPr></w:pPrDefault></w:docDefaults><w:style w:type="paragraph" w:default="1" w:styleId="Normal"><w:name w:val="Normal"/><w:qFormat/></w:style><w:style w:type="table" w:default="1" w:styleId="TableNormal"><w:name w:val="Normal Table"/><w:tblPr><w:tblInd w:w="0" w:type="dxa"/><w:tblCellMar><w:top w:w="0" w:type="dxa"/><w:left w:w="0" w:type="dxa"/><w:bottom w:w="0" w:type="dxa"/><w:right w:w="0" w:type="dxa"/></w:tblCellMar></w:tblPr></w:style></w:styles>"#,
        f = esc(&d.font),
        s = (d.size * 2.0).round() as u32
    )
}

fn core(ws: &Worksheet, file: &str) -> String {
    let title = ws.report.fill("{title}", file, 1, 1);
    let author = match ws.report.author.trim() {
        "" => format!("vNomen {}", env!("CARGO_PKG_VERSION")),
        a => a.to_string(),
    };
    format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<cp:coreProperties xmlns:cp="http://schemas.openxmlformats.org/package/2006/metadata/core-properties" xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:title>{}</dc:title><dc:creator>{}</dc:creator></cp:coreProperties>"#,
        esc(&title),
        esc(&author)
    )
}

const CONTENT_TYPES: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Default Extension="png" ContentType="image/png"/><Default Extension="jpeg" ContentType="image/jpeg"/><Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/><Override PartName="/word/styles.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.styles+xml"/><Override PartName="/word/settings.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.settings+xml"/><Override PartName="/docProps/core.xml" ContentType="application/vnd.openxmlformats-package.core-properties+xml"/></Types>"#;

const ROOT_RELS: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/><Relationship Id="rId2" Type="http://schemas.openxmlformats.org/package/2006/relationships/metadata/core-properties" Target="docProps/core.xml"/></Relationships>"#;

const SETTINGS: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:settings xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:m="http://schemas.openxmlformats.org/officeDocument/2006/math"><m:mathPr><m:mathFont m:val="Cambria Math"/><m:dispDef/><m:defJc m:val="left"/></m:mathPr><w:compat><w:compatSetting w:name="compatibilityMode" w:uri="http://schemas.microsoft.com/office/word" w:val="15"/></w:compat></w:settings>"#;

/// A zip archive with the files stored (not compressed).
fn zip(files: &[(String, Vec<u8>)]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut central = Vec::new();
    for (name, data) in files {
        let crc = crc32(data);
        let offset = out.len() as u32;
        let header = |sig: u32, central: bool| {
            let mut h = Vec::new();
            h.extend_from_slice(&sig.to_le_bytes());
            if central {
                h.extend_from_slice(&20u16.to_le_bytes()); // made by
            }
            h.extend_from_slice(&20u16.to_le_bytes()); // version needed
            h.extend_from_slice(&0x0800u16.to_le_bytes()); // names are UTF-8
            h.extend_from_slice(&0u16.to_le_bytes()); // stored
            h.extend_from_slice(&0u16.to_le_bytes()); // time
            h.extend_from_slice(&0x21u16.to_le_bytes()); // date: 1980-01-01
            h.extend_from_slice(&crc.to_le_bytes());
            h.extend_from_slice(&(data.len() as u32).to_le_bytes());
            h.extend_from_slice(&(data.len() as u32).to_le_bytes());
            h.extend_from_slice(&(name.len() as u16).to_le_bytes());
            h.extend_from_slice(&0u16.to_le_bytes()); // extra
            if central {
                h.extend_from_slice(&[0; 6]); // comment length, disk, internal attributes
                h.extend_from_slice(&0u32.to_le_bytes()); // external attributes
                h.extend_from_slice(&offset.to_le_bytes());
            }
            h.extend_from_slice(name.as_bytes());
            h
        };
        out.extend(header(0x0403_4b50, false));
        out.extend_from_slice(data);
        central.extend(header(0x0201_4b50, true));
    }
    let start = out.len() as u32;
    out.extend_from_slice(&central);
    out.extend_from_slice(&0x0605_4b50u32.to_le_bytes());
    out.extend_from_slice(&[0; 4]); // disk numbers
    out.extend_from_slice(&(files.len() as u16).to_le_bytes());
    out.extend_from_slice(&(files.len() as u16).to_le_bytes());
    out.extend_from_slice(&(central.len() as u32).to_le_bytes());
    out.extend_from_slice(&start.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes()); // comment
    out
}

fn crc32(data: &[u8]) -> u32 {
    let mut crc = !0u32;
    for &b in data {
        crc ^= b as u32;
        for _ in 0..8 {
            crc = if crc & 1 != 0 {
                (crc >> 1) ^ 0xEDB8_8320
            } else {
                crc >> 1
            };
        }
    }
    !crc
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::plot::PlotSpec;

    #[test]
    fn crc_matches_the_standard() {
        assert_eq!(crc32(b"123456789"), 0xCBF4_3926);
    }

    #[test]
    fn document_has_equations_tables_text_and_pictures() {
        let mut ws = Worksheet::from_script("F := 12 kN\nL := 5 m\nM := F*L/4\nM = kN*m");
        ws.add_text(300.0, 0.0, "the load <F>");
        ws.add_plot(0.0, 300.0, PlotSpec::new(&["sin(x)"], -3.0, 3.0));
        let results = ws.recalculate();
        let calls = std::cell::Cell::new(0);
        let fake_png = |_: &str, _: f32, _: f32| {
            calls.set(calls.get() + 1);
            Some(vec![0x89, b'P', b'N', b'G'])
        };
        let bytes = to_docx(&ws, &results, "Beam", &fake_png);
        assert_eq!(&bytes[..4], b"PK\x03\x04");
        let text = String::from_utf8_lossy(&bytes);
        assert!(text.contains("word/document.xml") && text.contains("word/media/image1.png"));
        assert!(
            text.contains("<m:oMath>") && text.contains("<m:f><m:num>"),
            "fractions as Office Math"
        );
        assert!(
            text.contains("<w:tbl>"),
            "F and the text side by side make a table"
        );
        assert!(text.contains("the load &lt;F&gt;"));
        assert!(text.contains(r#"r:embed="rIdImg1""#) && calls.get() == 1);
        assert!(text.contains(r#"<w:pgSz w:w="11905" w:h="16837"/>"#), "A4");
        assert!(!text.contains("header1.xml") && !text.contains("footer1.xml"));
    }

    #[test]
    fn what_is_below_does_not_squeeze_what_is_above() {
        let mut ws = Worksheet::new();
        // the estimated height of the matrix reaches past the note below it
        let m = ws.add_math(0.0, 0.0, "M := [1, 0, 0; 0, 1, 0; 0, 0, 1/2]");
        let k = ws.add_math(300.0, 0.0, "K := [1, 0, 0; 0, 1, 0; 0, 0, 1/3]");
        let under_m = ws.add_text(0.0, 90.0, "mass");
        let under_k = ws.add_text(300.0, 90.0, "stiffness");
        let plot = ws.add_plot(0.0, 200.0, PlotSpec::new(&["sin(x)"], -3.0, 3.0));
        let beside = ws.add_text(500.0, 230.0, "a note");
        let beside_too = ws.add_text(500.0, 300.0, "another");
        let below = ws.add_text(0.0, 430.0, "a long line ".repeat(9));
        let results = ws.recalculate();
        let by_id: HashMap<u64, &RegionResult> = results.iter().map(|r| (r.id, r)).collect();
        let lines: Vec<Vec<Vec<u64>>> = arrange(ws.regions.iter().collect(), &by_id)
            .iter()
            .map(|l| {
                (l.columns.iter())
                    .map(|c| c.iter().map(|p| p.region.id).collect())
                    .collect()
            })
            .collect();
        assert_eq!(
            lines,
            [
                vec![vec![m], vec![k]],
                vec![vec![under_m], vec![under_k]],
                vec![vec![plot], vec![beside, beside_too]],
                vec![vec![below]],
            ]
        );
    }

    #[test]
    fn tables_are_word_tables() {
        let mut ws = Worksheet::from_script("a := 2 m");
        let mut t = TableSpec::new(2, 2);
        t.set(0, 0, "Name & value".into());
        t.set(1, 1, "=a > 1 m".into());
        ws.add_table(40.0, 100.0, t.clone());
        // beside another region it sits in a layout table
        ws.add_table(400.0, 100.0, t);
        let bytes = to_docx(&ws, &ws.recalculate(), "T", &|_, _, _| None);
        let text = String::from_utf8_lossy(&bytes);
        assert!(text.contains("<w:tblHeader/>") && text.contains("Name &amp; value"));
        assert_eq!(text.matches("<w:tbl>").count(), 3);
        assert!(
            !text.contains("</w:tbl></w:tc>"),
            "a cell ends with a paragraph"
        );
        assert!(text.contains(">OK</m:t>"));
    }

    #[test]
    fn headers_and_footers_are_word_parts() {
        let mut ws = Worksheet::from_script("x := 1");
        ws.report.project = "A & B".into();
        ws.report.author = "Ann".into();
        ws.report.standard_layout();
        let bytes = to_docx(&ws, &ws.recalculate(), "Beam", &|_, _, _| None);
        let text = String::from_utf8_lossy(&bytes);
        for part in ["header", "footer"] {
            // the part, its type, its relationship and the reference to it
            assert!(text.contains(&format!("word/{part}1.xml")));
            assert!(text.contains(&format!("PartName=\"/word/{part}1.xml\"")));
            assert!(text.contains(&format!("Target=\"{part}1.xml\"")));
            assert!(text.contains(&format!("<w:{part}Reference w:type=\"default\"")));
        }
        assert!(text.contains("A &amp; B") && text.contains("<dc:creator>Ann</dc:creator>"));
        assert!(text.contains(" PAGE ") && text.contains(" NUMPAGES "));
    }
}
