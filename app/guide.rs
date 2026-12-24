//! Build step: the user guide (`docs/manual/*.md`) as one offline web page
//! with the GIFs inside, which the app opens from Help → User guide.
//! Chapters are linked to each other and to their headings, and a search box
//! filters the guide as you type.

use pulldown_cmark::{CowStr, Event, HeadingLevel, Options, Parser, Tag, TagEnd, html};
use std::fmt::Write as _;
use std::path::Path;

/// The chapters, in order (file names in docs/manual without `.md`).
const CHAPTERS: [&str; 13] = [
    "index",
    "getting-started",
    "writing-math",
    "units",
    "functions-matrices",
    "text-and-layout",
    "plots",
    "export",
    "shortcuts",
    "settings",
    "agents",
    "functions",
    "promises",
];

pub fn build(manual: &Path, out: &Path, version: &str) -> std::io::Result<()> {
    let mut nav = String::new();
    let mut body = String::new();
    for name in CHAPTERS {
        let md = std::fs::read_to_string(manual.join(format!("{name}.md")))?;
        let (html, title, subheads) = chapter(&md, name, manual)?;
        let _ = write!(nav, r##"<li><a href="#{name}">{}</a>"##, esc(&title));
        if !subheads.is_empty() && name != "index" {
            nav.push_str("<ul>");
            for (id, text) in &subheads {
                let _ = write!(nav, r##"<li><a href="#{id}">{}</a></li>"##, esc(text));
            }
            nav.push_str("</ul>");
        }
        nav.push_str("</li>");
        let _ = write!(
            body,
            r#"<section class="chapter" id="{name}">{html}</section>"#
        );
    }
    let page = TEMPLATE
        .replace("{{VERSION}}", version)
        .replace("{{NAV}}", &nav)
        .replace("{{BODY}}", &body);
    std::fs::write(out, page)
}

/// One chapter as HTML, its title and its `##` headings (id, text).
#[allow(clippy::type_complexity)]
fn chapter(
    md: &str,
    name: &str,
    manual: &Path,
) -> std::io::Result<(String, String, Vec<(String, String)>)> {
    let events: Vec<Event> =
        Parser::new_ext(md, Options::ENABLE_TABLES | Options::ENABLE_STRIKETHROUGH).collect();
    let mut out: Vec<Event> = Vec::new();
    let (mut title, mut subheads) = (String::new(), Vec::new());
    let mut i = 0;
    while i < events.len() {
        match &events[i] {
            Event::Start(Tag::Heading { level, .. }) => {
                // the heading's text, for its id
                let mut text = String::new();
                let mut j = i + 1;
                while !matches!(events[j], Event::End(TagEnd::Heading(_))) {
                    if let Event::Text(t) | Event::Code(t) = &events[j] {
                        text.push_str(t);
                    }
                    j += 1;
                }
                let id = if *level == HeadingLevel::H1 {
                    format!("{name}-top")
                } else {
                    format!("{name}-{}", slug(&text))
                };
                if *level == HeadingLevel::H1 {
                    title = text.clone();
                } else if *level == HeadingLevel::H2 {
                    subheads.push((id.clone(), text.clone()));
                }
                out.push(Event::Start(Tag::Heading {
                    level: *level,
                    id: Some(id.into()),
                    classes: Vec::new(),
                    attrs: Vec::new(),
                }));
                out.extend(events[i + 1..=j].iter().cloned());
                i = j + 1;
                continue;
            }
            Event::Start(Tag::Link {
                link_type,
                dest_url,
                title,
                id,
            }) => {
                out.push(Event::Start(Tag::Link {
                    link_type: *link_type,
                    dest_url: link(dest_url, name),
                    title: title.clone(),
                    id: id.clone(),
                }));
            }
            Event::Start(Tag::Image {
                link_type,
                dest_url,
                title,
                id,
            }) => {
                let path = manual.join(dest_url.as_ref());
                let bytes = std::fs::read(&path)?;
                let mime = if dest_url.ends_with(".gif") {
                    "image/gif"
                } else if dest_url.ends_with(".svg") {
                    "image/svg+xml"
                } else {
                    "image/png"
                };
                let src = format!("data:{mime};base64,{}", base64(&bytes));
                out.push(Event::Start(Tag::Image {
                    link_type: *link_type,
                    dest_url: src.into(),
                    title: title.clone(),
                    id: id.clone(),
                }));
            }
            e => out.push(e.clone()),
        }
        i += 1;
    }
    let mut s = String::new();
    html::push_html(&mut s, out.into_iter());
    Ok((s, title, subheads))
}

/// `units.md` → `#units`, `units.md#x` → `#units-x`, `#x` → `#<this>-x`; web links stay.
fn link<'a>(dest: &CowStr<'a>, this: &str) -> CowStr<'a> {
    if dest.contains("://") || dest.starts_with("mailto:") {
        return dest.clone();
    }
    let (file, anchor) = dest.split_once('#').unwrap_or((dest, ""));
    let page = file
        .strip_suffix(".md")
        .unwrap_or(if file.is_empty() { this } else { file });
    if anchor.is_empty() {
        format!("#{page}").into()
    } else {
        format!("#{page}-{anchor}").into()
    }
}

fn slug(text: &str) -> String {
    let mut s = String::new();
    for c in text.chars().flat_map(char::to_lowercase) {
        if c.is_alphanumeric() {
            s.push(c);
        } else if !s.ends_with('-') && !s.is_empty() {
            s.push('-');
        }
    }
    s.trim_end_matches('-').to_string()
}

fn esc(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

fn base64(data: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut s = String::with_capacity(data.len().div_ceil(3) * 4);
    for c in data.chunks(3) {
        let n = (u32::from(c[0]) << 16)
            | (u32::from(*c.get(1).unwrap_or(&0)) << 8)
            | u32::from(*c.get(2).unwrap_or(&0));
        for k in 0..4 {
            if k <= c.len() {
                s.push(T[(n >> (18 - 6 * k) & 63) as usize] as char);
            } else {
                s.push('=');
            }
        }
    }
    s
}

const TEMPLATE: &str = r##"<!DOCTYPE html>
<html lang="en"><head><meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>vNomen {{VERSION}} — User guide</title>
<style>
:root { --bg:#fbfbfa; --fg:#1f2328; --weak:#6b7280; --line:#e3e4e8; --side:#f3f4f6; --acc:#1f6feb; --code:#eef0f3; --mark:#ffe58a; }
@media (prefers-color-scheme: dark) { :root { --bg:#16181c; --fg:#e6e6e6; --weak:#9aa0a8; --line:#30343b; --side:#1d2025; --acc:#6ea8fe; --code:#262a31; --mark:#6b5a12; } }
* { box-sizing: border-box; }
html { scroll-behavior: smooth; scroll-padding-top: 16px; }
body { margin:0; font:16px/1.6 "Segoe UI", system-ui, -apple-system, sans-serif; color:var(--fg); background:var(--bg); }
aside { position:fixed; top:0; left:0; bottom:0; width:290px; overflow-y:auto; background:var(--side); border-right:1px solid var(--line); padding:18px 16px 40px; }
aside h1 { font-size:20px; margin:0 0 2px; } aside .ver { color:var(--weak); font-size:13px; margin-bottom:14px; }
#q { width:100%; padding:8px 10px; font:inherit; font-size:15px; border:1px solid var(--line); border-radius:6px; background:var(--bg); color:var(--fg); }
#q:focus { outline:2px solid var(--acc); border-color:transparent; }
#count { color:var(--weak); font-size:13px; min-height:20px; margin:4px 2px 8px; }
nav ul { list-style:none; padding:0; margin:0; } nav li { margin:2px 0; }
nav > ul > li > a { font-weight:600; } nav ul ul { margin:2px 0 8px 12px; font-size:14px; }
nav a { color:var(--fg); text-decoration:none; display:block; padding:2px 6px; border-radius:4px; }
nav a:hover, nav a.here { background:var(--line); }
main { margin-left:290px; padding:24px 48px 120px; max-width:1010px; }
section.chapter { padding-bottom:28px; border-bottom:1px solid var(--line); margin-bottom:28px; }
h1 { font-size:30px; margin:8px 0 12px; } h2 { font-size:22px; margin:30px 0 8px; } h3 { font-size:18px; }
a { color:var(--acc); }
code { font:14px/1.4 Consolas, "Cascadia Mono", monospace; background:var(--code); padding:1px 5px; border-radius:4px; }
pre { background:var(--code); padding:12px 14px; border-radius:6px; overflow-x:auto; } pre code { padding:0; background:none; }
table { border-collapse:collapse; margin:10px 0 16px; width:100%; } th, td { border:1px solid var(--line); padding:6px 10px; text-align:left; vertical-align:top; }
th { background:var(--side); }
img { max-width:100%; border:1px solid var(--line); border-radius:8px; margin:6px 0; box-shadow:0 2px 10px rgba(0,0,0,.08); }
mark { background:var(--mark); color:inherit; border-radius:2px; }
.hidden { display:none !important; }
.key { font-size:12px; color:var(--weak); }
@media (max-width: 800px) { aside { position:static; width:auto; } main { margin:0; padding:16px; } }
@media print { aside { display:none; } main { margin:0; } }
</style></head>
<body>
<aside>
<h1>vNomen</h1><div class="ver">User guide · version {{VERSION}}</div>
<input id="q" type="search" placeholder="Search the guide   ( / )" autocomplete="off">
<div id="count"></div>
<nav><ul>{{NAV}}</ul></nav>
</aside>
<main id="main">{{BODY}}</main>
<script>
// Search: keep the blocks (paragraphs, list items, table rows, …) that hold
// every word typed, highlight the words, hide the rest.
const q = document.getElementById('q'), count = document.getElementById('count');
const blocks = [...document.querySelectorAll('main p, main li, main tr, main pre, main h2, main h3, main img')];
const original = new Map(blocks.map(b => [b, b.innerHTML]));
function headingOf(el) { let n = el; while (n && !/^H[1-3]$/.test(n.tagName)) n = n.previousElementSibling || n.parentElement; return n; }
function run() {
  const words = q.value.toLowerCase().split(/\s+/).filter(w => w.length > 0);
  document.querySelectorAll('.hidden').forEach(e => e.classList.remove('hidden'));
  blocks.forEach(b => { if (b.innerHTML !== original.get(b)) b.innerHTML = original.get(b); });
  if (!words.length) { count.textContent = ''; return; }
  let hits = 0; const keep = new Set();
  for (const b of blocks) {
    const text = b.textContent.toLowerCase();
    if (b.tagName !== 'IMG' && words.every(w => text.includes(w))) {
      hits++; keep.add(b);
      let p = b.parentElement; while (p && p.id !== 'main') { keep.add(p); p = p.parentElement; }
      const h = headingOf(b); if (h) keep.add(h);
      const t = b.closest('table'); if (t) { keep.add(t); t.querySelectorAll('th').forEach(th => keep.add(th.parentElement)); }
      mark(b, words);
    }
  }
  for (const b of blocks) if (!keep.has(b)) b.classList.add('hidden');
  document.querySelectorAll('main section, main ul, main ol, main table, main h1').forEach(e => { if (![...keep].some(k => e.contains(k))) e.classList.add('hidden'); });
  count.textContent = hits ? hits + (hits === 1 ? ' match' : ' matches') + ' — Esc clears' : 'Nothing found';
}
function mark(el, words) {
  const walker = document.createTreeWalker(el, NodeFilter.SHOW_TEXT); const nodes = [];
  while (walker.nextNode()) nodes.push(walker.currentNode);
  const re = new RegExp('(' + words.map(w => w.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')).join('|') + ')', 'gi');
  for (const n of nodes) {
    if (!re.test(n.nodeValue)) continue; re.lastIndex = 0;
    const span = document.createElement('span'); span.innerHTML = n.nodeValue.replace(/[&<>]/g, c => ({'&':'&amp;','<':'&lt;','>':'&gt;'}[c])).replace(re, '<mark>$1</mark>');
    n.replaceWith(...span.childNodes);
  }
}
q.addEventListener('input', run);
q.addEventListener('keydown', e => {
  if (e.key === 'Escape') { q.value = ''; run(); }
  if (e.key === 'Enter') { const m = document.querySelector('main mark'); if (m) m.scrollIntoView({block:'center'}); }
});
document.addEventListener('keydown', e => { if (e.key === '/' && document.activeElement !== q) { e.preventDefault(); q.focus(); } });
document.querySelectorAll('nav a').forEach(a => a.addEventListener('click', () => { if (q.value) { q.value = ''; run(); } }));
// the chapter being read is marked in the list
const links = new Map([...document.querySelectorAll('nav > ul > li > a')].map(a => [a.getAttribute('href').slice(1), a]));
const io = new IntersectionObserver(es => es.forEach(e => { if (e.isIntersecting) { links.forEach(a => a.classList.remove('here')); const a = links.get(e.target.id); if (a) a.classList.add('here'); } }), { rootMargin: '0px 0px -70% 0px' });
document.querySelectorAll('section.chapter').forEach(s => io.observe(s));
</script>
</body></html>
"##;
