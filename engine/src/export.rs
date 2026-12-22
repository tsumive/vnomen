//! HTML export: the worksheet as one self-contained web page. Math is MathML
//! (2-D fractions, roots, powers and matrices in any modern browser), plots
//! are inline SVG, and regions keep their places on the page. Because it is
//! built from the engine alone, the CLI and the app export the same page.

use crate::ast::Expr;
use crate::mathbox;
use crate::plot;
use crate::worksheet::{RegionKind, RegionResult, Worksheet};
use std::fmt::Write;

/// Page width in CSS pixels, as in the app (A4 at 96 dpi).
const PAGE_WIDTH: f32 = 794.0;
const MARGIN: f32 = 40.0;

pub fn escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// The worksheet as an HTML page; `results` from [`Worksheet::recalculate`].
pub fn to_html(ws: &Worksheet, results: &[RegionResult], title: &str) -> String {
    let mut body = String::new();
    let mut bottom: f32 = 0.0;
    for id in ws.evaluation_order() {
        let Some(region) = ws.regions.iter().find(|r| r.id == id) else {
            continue;
        };
        let result = results.iter().find(|r| r.id == id);
        let (inner, height, class) = match &region.kind {
            RegionKind::Text { text, format } => (
                crate::richtext::to_html(text, format),
                24.0 * text.split('\n').count() as f32,
                "text",
            ),
            RegionKind::Math { source } => (
                math_region(source, result, region.fsa),
                crate::worksheet::region_height(&region.kind, result),
                "math",
            ),
            RegionKind::Plot(spec) => {
                let data = match result.and_then(|r| r.plot.clone()) {
                    Some(d) => d,
                    None => plot::compute(&crate::eval::Env::new(), spec),
                };
                let svg = plot::to_svg_with_id(spec, &data, &format!("plot{id}"));
                let svg = svg
                    .trim_end()
                    .replacen(" font-family=\"sans-serif\"", "", 1);
                (svg, spec.height + 8.0, "plot")
            }
            RegionKind::Table(t) => (
                crate::table::to_html(t, result),
                t.estimated_height(result) + 8.0,
                "table",
            ),
            RegionKind::Image(p) => (
                format!(
                    "<img src=\"data:{};base64,{}\" width=\"{}\" height=\"{}\" alt=\"picture\">",
                    p.mime(),
                    p.data,
                    p.width,
                    p.height
                ),
                p.height + 8.0,
                "image",
            ),
        };
        bottom = bottom.max(region.y + height);
        // text with a width wraps at it, as on the page
        let wrap = match &region.kind {
            RegionKind::Text { format, .. } => format
                .width
                .map(|w| format!(";width:{w:.0}px;white-space:normal;overflow-wrap:anywhere")),
            _ => None,
        }
        .unwrap_or_default();
        let _ = writeln!(
            body,
            r#"<div class="region {class}" style="left:{:.0}px;top:{:.0}px{wrap}">{inner}</div>"#,
            region.x + MARGIN,
            region.y + MARGIN
        );
    }
    let height = (bottom + 2.0 * MARGIN).max(400.0);
    // a web page is one long page: header at the top, footer at the end, and
    // the places that hold a page number left out
    for (class, line) in [
        ("top", ws.report.shown_header()),
        ("end", ws.report.shown_footer()),
    ] {
        let Some(line) = line else { continue };
        let parts: Vec<String> = line
            .iter()
            .map(|t| {
                let numbered = t.contains("{page}") || t.contains("{pages}");
                let t = if numbered { "" } else { t };
                format!("<span>{}</span>", escape(&ws.report.fill(t, title, 1, 1)))
            })
            .collect();
        if parts.iter().any(|p| p != "<span></span>") {
            let _ = writeln!(
                body,
                r#"<div class="line {class}">{}</div>"#,
                parts.concat()
            );
        }
    }
    format!(
        r#"<!DOCTYPE html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="generator" content="vNomen {version}">
<title>{title}</title>
<style>
  body {{ background: #eceff3; margin: 0; padding: 24px; font-family: "Segoe UI", system-ui, sans-serif; }}
  .page {{ position: relative; width: {PAGE_WIDTH}px; min-height: {height:.0}px; margin: 0 auto;
           background: white; box-shadow: 0 2px 8px rgba(0,0,0,.15); }}
  .region {{ position: absolute; white-space: nowrap; }}
  .text, .table {{ font-size: 15px; }}
  .line {{ position: absolute; left: {MARGIN}px; right: {MARGIN}px; display: grid; font-size: 11px;
           grid-template-columns: 1fr 1fr 1fr; color: #555; }}
  .line span:nth-child(2) {{ text-align: center; }}
  .line span:nth-child(3) {{ text-align: right; }}
  .top {{ top: 10px; border-bottom: 1px solid #bbb; padding-bottom: 3px; }}
  .end {{ bottom: 10px; border-top: 1px solid #bbb; padding-top: 3px; }}
  /* a font with an OpenType MATH table stretches brackets and roots */
  .math math {{ font-size: 17px; font-family: "Cambria Math", "STIX Two Math", "Latin Modern Math", math; }}
  .error {{ color: #c62828; font-size: 12px; margin-top: 2px; }}
  .bad {{ border-left: 2px solid #c62828; padding-left: 4px; }}
  @media print {{ body {{ background: none; padding: 0; }} .page {{ box-shadow: none; }} }}
</style>
</head>
<body>
<div class="page">
{body}</div>
</body>
</html>
"#,
        version = env!("CARGO_PKG_VERSION"),
        title = escape(title),
    )
}

/// Extra text rows a math region needs beyond one line (fractions, matrices, an error line).
pub fn math_rows(source: &str, result: Option<&RegionResult>) -> usize {
    mathbox::region(source, result, false).rows
}

/// One math region as MathML (or its source, if it does not parse), with its
/// error under it.
fn math_region(source: &str, result: Option<&RegionResult>, fsa: bool) -> String {
    let laid = mathbox::region(source, result, fsa);
    let Some(m) = laid.math else {
        let msg = laid.error.unwrap_or_default();
        return format!(
            r#"<div class="bad"><code>{}</code><div class="error">⚠ {}</div></div>"#,
            escape(source),
            escape(&msg)
        );
    };
    let math = format!(
        r#"<math displaystyle="true"><mrow>{}</mrow></math>"#,
        mathbox::to_mathml(&m)
    );
    match laid.error {
        Some(e) => format!(
            r#"<div class="bad">{math}<div class="error">⚠ {}</div></div>"#,
            escape(&e)
        ),
        None => math,
    }
}

/// `1.2e-5` → 1.2·10⁻⁵ as MathML.
#[cfg(test)]
fn number_ml(s: &str) -> String {
    mathbox::to_mathml(&mathbox::number(s))
}

/// Presentation MathML for an expression (without the `<math>` element).
pub fn expr_ml(e: &Expr) -> String {
    mathbox::to_mathml(&mathbox::expr(e))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::plot::PlotSpec;

    #[test]
    fn text_wraps_at_its_width() {
        let mut ws = Worksheet::new();
        let id = ws.add_text(0.0, 0.0, "a long line");
        if let Some(RegionKind::Text { format, .. }) = ws.region_mut(id).map(|r| &mut r.kind) {
            format.width = Some(300.0);
        }
        let html = to_html(&ws, &[], "t");
        assert!(html.contains("width:300px;white-space:normal"), "{html}");
    }

    #[test]
    fn page_has_math_plots_and_errors() {
        let mut ws = Worksheet::from_script(
            "F := 12 kN\nM := F*5 m/4\nM = kN*m\nA := [1, 2; 3, 4]\nA^-1 =\ndiff(x^3, x) ->\nq =",
        );
        ws.add_text(0.0, 300.0, "Beam <check>");
        ws.add_plot(0.0, 340.0, PlotSpec::new(&["sin(x)"], -3.0, 3.0));
        let html = to_html(&ws, &ws.recalculate(), "Beam & co");
        assert!(html.starts_with("<!DOCTYPE html>"));
        assert!(html.contains("<title>Beam &amp; co</title>"));
        assert!(html.contains("Beam &lt;check&gt;"), "text is escaped");
        assert!(html.contains("<mfrac>"), "fractions are 2-D");
        assert!(html.contains(
            "<mn>15</mn><mspace width=\"0.2em\"/><mi mathvariant=\"normal\">kN</mi><mo>·</mo>"
        ));
        assert!(html.contains("<mtable>"), "matrices");
        assert!(
            html.contains("<mo>→</mo><mrow><mn>3</mn></mrow><mo>·</mo>"),
            "symbolic result: {html}"
        );
        assert!(html.contains("'q' is not defined"));
        assert!(!html.contains("class=\"line"));
        ws.report.author = "Ann <x>".into();
        ws.report.standard_layout();
        let html = to_html(&ws, &[], "Beam");
        assert!(html.contains("<span>Ann &lt;x&gt;</span><span>Beam</span><span></span>"));
        assert!(html.contains("<svg") && html.contains("clipPath id=\"plot"));
    }

    #[test]
    fn numbers() {
        assert_eq!(
            number_ml("1.2e-5"),
            "<mn>1.2</mn><mo>·</mo><msup><mn>10</mn><mn>−5</mn></msup>"
        );
        assert_eq!(
            number_ml("3 + 4i"),
            "<mn>3</mn><mo>+</mo><mn>4</mn><mi mathvariant=\"normal\">i</mi>"
        );
        assert_eq!(number_ml("-2"), "<mo>−</mo><mn>2</mn>");
    }
}
