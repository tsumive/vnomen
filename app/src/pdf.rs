//! A small PDF writer for printing: pages that place images (the rendered
//! sheets) with a transform and an optional clip, plus a few lines and
//! Helvetica labels. Images are stored once, Flate-compressed.
//!
//! Each sheet image carries its text as an invisible layer on top (like a
//! scanned page after text recognition), so the PDF can be searched and its
//! text selected and copied. That text uses a Unicode font (`/F2`) whose
//! character codes are the UTF-16 code units of the text.

use std::fmt::Write as _;

/// A raster image: 8-bit RGB, or gray when `gray`.
pub struct PdfImage {
    pub width: usize,
    pub height: usize,
    pub gray: bool,
    pub data: Vec<u8>,
    /// Size of the sheet the image shows, in points (`texts` are placed in it).
    pub size: [f32; 2],
    /// The text on the sheet, laid invisibly over the image.
    pub texts: Vec<PdfText>,
}

/// A line of text on a sheet: from `x` at the `baseline` (points from the
/// sheet's top-left), `width` long, in a font of `size` points.
#[derive(Clone, Debug, PartialEq)]
pub struct PdfText {
    pub x: f32,
    pub baseline: f32,
    pub size: f32,
    pub width: f32,
    pub text: String,
}

/// Width of every character of the text font, in thousandths of the size.
const TEXT_ADVANCE: f32 = 500.0;

/// ToUnicode map of the text font: each code is its own UTF-16 code unit.
fn to_unicode_cmap() -> String {
    let mut s = String::from(
        "/CIDInit /ProcSet findresource begin\n12 dict begin\nbegincmap\n/CIDSystemInfo << /Registry (Adobe) /Ordering (UCS) /Supplement 0 >> def\n/CMapName /vNomen-UCS def\n/CMapType 2 def\n1 begincodespacerange\n<0000> <FFFF>\nendcodespacerange\n",
    );
    // ranges may not cross a high-byte boundary: one per high byte, 100 per block
    for block in (0..256).collect::<Vec<u32>>().chunks(100) {
        let _ = writeln!(s, "{} beginbfrange", block.len());
        for hi in block {
            let _ = writeln!(s, "<{hi:02X}00> <{hi:02X}FF> <{hi:02X}00>");
        }
        s.push_str("endbfrange\n");
    }
    s.push_str("endcmap\nCMapName currentdict /CMap defineresource pop\nend\nend");
    s
}

/// Where an image goes on a page, in points from the top-left corner
/// (`x, y, w, h`), with an optional clip rectangle (same coordinates).
pub struct Placement {
    pub image: usize,
    pub rect: [f32; 4],
    pub clip: Option<[f32; 4]>,
}

#[derive(Default)]
pub struct PdfPage {
    pub width: f32,
    pub height: f32,
    pub placements: Vec<Placement>,
    /// Lines (x0, y0, x1, y1), top-left coordinates, 0.5 pt gray.
    pub lines: Vec<[f32; 4]>,
    /// Rectangles outlined (x, y, w, h).
    pub frames: Vec<[f32; 4]>,
    /// Text (x, baseline y, size, text) in Helvetica.
    pub labels: Vec<(f32, f32, f32, String)>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Duplex {
    Simplex,
    /// Booklets: two-sided, flipped on the short edge.
    ShortEdge,
}

fn escape_text(s: &str) -> String {
    let mut out = String::new();
    for c in s.chars() {
        match c {
            '(' | ')' | '\\' => {
                out.push('\\');
                out.push(c);
            }
            c if (' '..='~').contains(&c) => out.push(c),
            '—' | '–' => out.push('-'),
            _ => out.push('?'),
        }
    }
    out
}

fn n(v: f32) -> String {
    let s = format!("{v:.3}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s == "-0" { "0".into() } else { s.to_string() }
}

/// The whole PDF file.
pub fn write(images: &[PdfImage], pages: &[PdfPage], duplex: Duplex, title: &str) -> Vec<u8> {
    let mut out: Vec<u8> = Vec::new();
    let mut offsets: Vec<usize> = Vec::new();
    out.extend_from_slice(b"%PDF-1.7\n%\xE2\xE3\xCF\xD3\n");
    // object numbers: 1 catalog, 2 pages, 3 font, 4 info, 5–8 the text font
    // (Type0, CID font, descriptor, ToUnicode), then images, then (page, content) pairs
    let image_obj = |i: usize| 9 + i;
    let page_obj = |p: usize| 9 + images.len() + 2 * p;
    let total = 8 + images.len() + 2 * pages.len();
    let obj = |out: &mut Vec<u8>, offsets: &mut Vec<usize>, body: &[u8]| {
        offsets.push(out.len());
        let num = offsets.len();
        out.extend_from_slice(format!("{num} 0 obj\n").as_bytes());
        out.extend_from_slice(body);
        out.extend_from_slice(b"\nendobj\n");
    };
    let duplex_name = match duplex {
        Duplex::Simplex => "/Simplex",
        Duplex::ShortEdge => "/DuplexFlipShortEdge",
    };
    obj(
        &mut out,
        &mut offsets,
        format!("<< /Type /Catalog /Pages 2 0 R /ViewerPreferences << /Duplex {duplex_name} /PrintScaling /None >> >>").as_bytes(),
    );
    let kids: Vec<String> = (0..pages.len())
        .map(|p| format!("{} 0 R", page_obj(p)))
        .collect();
    obj(
        &mut out,
        &mut offsets,
        format!(
            "<< /Type /Pages /Count {} /Kids [{}] >>",
            pages.len(),
            kids.join(" ")
        )
        .as_bytes(),
    );
    obj(
        &mut out,
        &mut offsets,
        b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>",
    );
    obj(
        &mut out,
        &mut offsets,
        format!("<< /Title ({}) /Producer (vNomen) >>", escape_text(title)).as_bytes(),
    );
    obj(&mut out, &mut offsets, b"<< /Type /Font /Subtype /Type0 /BaseFont /Helvetica /Encoding /Identity-H /DescendantFonts [6 0 R] /ToUnicode 8 0 R >>");
    obj(
        &mut out,
        &mut offsets,
        format!(
            "<< /Type /Font /Subtype /CIDFontType2 /BaseFont /Helvetica /CIDSystemInfo << /Registry (Adobe) /Ordering (Identity) /Supplement 0 >> /FontDescriptor 7 0 R /DW {TEXT_ADVANCE} /CIDToGIDMap /Identity >>"
        )
        .as_bytes(),
    );
    obj(
        &mut out,
        &mut offsets,
        b"<< /Type /FontDescriptor /FontName /Helvetica /Flags 32 /FontBBox [-166 -225 1000 931] /ItalicAngle 0 /Ascent 718 /Descent -207 /CapHeight 718 /StemV 88 >>",
    );
    let cmap = to_unicode_cmap();
    obj(
        &mut out,
        &mut offsets,
        format!("<< /Length {} >>\nstream\n{cmap}\nendstream", cmap.len()).as_bytes(),
    );
    for img in images {
        let data = miniz_oxide::deflate::compress_to_vec_zlib(&img.data, 6);
        let mut body = format!(
            "<< /Type /XObject /Subtype /Image /Width {} /Height {} /ColorSpace /{} /BitsPerComponent 8 /Interpolate true /Filter /FlateDecode /Length {} >>\nstream\n",
            img.width,
            img.height,
            if img.gray { "DeviceGray" } else { "DeviceRGB" },
            data.len()
        )
        .into_bytes();
        body.extend_from_slice(&data);
        body.extend_from_slice(b"\nendstream");
        obj(&mut out, &mut offsets, &body);
    }
    for (p, page) in pages.iter().enumerate() {
        let h = page.height;
        let mut c = String::new();
        let mut used = Vec::new();
        for pl in &page.placements {
            let [x, y, w, hh] = pl.rect;
            c.push_str("q\n");
            if let Some([cx, cy, cw, ch]) = pl.clip {
                let _ = writeln!(c, "{} {} {} {} re W n", n(cx), n(h - cy - ch), n(cw), n(ch));
            }
            let _ = writeln!(
                c,
                "q {} 0 0 {} {} {} cm /Im{} Do Q",
                n(w),
                n(hh),
                n(x),
                n(h - y - hh),
                pl.image
            );
            // the sheet's text, invisible (render mode 3), in the sheet's own points
            if let Some(img) = images.get(pl.image).filter(|i| !i.texts.is_empty()) {
                let [sw, sh] = img.size;
                let _ = writeln!(
                    c,
                    "{} 0 0 {} {} {} cm\nBT 3 Tr",
                    n(w / sw),
                    n(hh / sh),
                    n(x),
                    n(h - y - hh)
                );
                for t in &img.texts {
                    let units: Vec<u16> = t.text.encode_utf16().collect();
                    if units.is_empty() || t.size <= 0.0 {
                        continue;
                    }
                    // stretch the run to the width it has on the sheet
                    let natural = units.len() as f32 * TEXT_ADVANCE / 1000.0 * t.size;
                    let tz = (t.width / natural * 100.0).clamp(1.0, 10000.0);
                    let hex: String = units.iter().map(|u| format!("{u:04X}")).collect();
                    let _ = writeln!(
                        c,
                        "/F2 {} Tf {} Tz 1 0 0 1 {} {} Tm <{hex}> Tj",
                        n(t.size),
                        n(tz),
                        n(t.x),
                        n(sh - t.baseline)
                    );
                }
                c.push_str("ET\n");
            }
            c.push_str("Q\n");
            if !used.contains(&pl.image) {
                used.push(pl.image);
            }
        }
        if !page.lines.is_empty() || !page.frames.is_empty() {
            c.push_str("q 0.5 w 0.45 G\n");
            for [x0, y0, x1, y1] in &page.lines {
                let _ = writeln!(c, "{} {} m {} {} l S", n(*x0), n(h - y0), n(*x1), n(h - y1));
            }
            for [x, y, w, hh] in &page.frames {
                let _ = writeln!(c, "{} {} {} {} re S", n(*x), n(h - y - hh), n(*w), n(*hh));
            }
            c.push_str("Q\n");
        }
        for (x, y, size, text) in &page.labels {
            let _ = writeln!(
                c,
                "BT 0.35 g /F1 {} Tf {} {} Td ({}) Tj ET",
                n(*size),
                n(*x),
                n(h - y),
                escape_text(text)
            );
        }
        let xobjects: Vec<String> = used
            .iter()
            .map(|i| format!("/Im{i} {} 0 R", image_obj(*i)))
            .collect();
        obj(
            &mut out,
            &mut offsets,
            format!(
                "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {} {}] /Resources << /Font << /F1 3 0 R /F2 5 0 R >> /XObject << {} >> >> /Contents {} 0 R >>",
                n(page.width),
                n(page.height),
                xobjects.join(" "),
                page_obj(p) + 1
            )
            .as_bytes(),
        );
        let data = miniz_oxide::deflate::compress_to_vec_zlib(c.as_bytes(), 6);
        let mut body = format!(
            "<< /Length {} /Filter /FlateDecode >>\nstream\n",
            data.len()
        )
        .into_bytes();
        body.extend_from_slice(&data);
        body.extend_from_slice(b"\nendstream");
        obj(&mut out, &mut offsets, &body);
    }
    debug_assert_eq!(offsets.len(), total);
    let xref = out.len();
    let mut tail = format!("xref\n0 {}\n0000000000 65535 f \n", total + 1);
    for o in &offsets {
        let _ = writeln!(tail, "{o:010} 00000 n ");
    }
    let _ = write!(
        tail,
        "trailer\n<< /Size {} /Root 1 0 R /Info 4 0 R >>\nstartxref\n{xref}\n%%EOF\n",
        total + 1
    );
    out.extend_from_slice(tail.as_bytes());
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writes_a_valid_looking_pdf() {
        let text = PdfText {
            x: 10.0,
            baseline: 20.0,
            size: 12.0,
            width: 40.0,
            text: "M := 15 kN·m".into(),
        };
        let img = PdfImage {
            width: 2,
            height: 1,
            gray: false,
            data: vec![255, 0, 0, 0, 0, 255],
            size: [100.0, 50.0],
            texts: vec![text],
        };
        let page = PdfPage {
            width: 595.0,
            height: 842.0,
            placements: vec![Placement {
                image: 0,
                rect: [10.0, 10.0, 100.0, 50.0],
                clip: None,
            }],
            labels: vec![(20.0, 830.0, 8.0, "Page 1 (of 1)".into())],
            ..Default::default()
        };
        let pdf = write(&[img], &[page], Duplex::ShortEdge, "t");
        let s = String::from_utf8_lossy(&pdf);
        assert!(s.starts_with("%PDF-1.7"));
        assert!(
            s.contains("/Count 1")
                && s.contains("/DuplexFlipShortEdge")
                && s.ends_with(
                    "%%EOF
"
                )
        );
        // the xref offsets (bytes) point at the objects
        let tail = std::str::from_utf8(&pdf[pdf.len() - 40..]).unwrap();
        let xref_at: usize = tail
            .rsplit(
                "startxref
",
            )
            .next()
            .unwrap()
            .lines()
            .next()
            .unwrap()
            .parse()
            .unwrap();
        assert!(pdf[xref_at..].starts_with(b"xref"));
        let entry = std::str::from_utf8(&pdf[xref_at..xref_at + 60])
            .unwrap()
            .lines()
            .nth(3)
            .unwrap()[..10]
            .parse::<usize>()
            .unwrap();
        assert!(pdf[entry..].starts_with(b"1 0 obj"));
    }
}
