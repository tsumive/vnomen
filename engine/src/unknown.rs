//! Parts of a worksheet file that this version does not know: fields of a newer
//! vNomen, or a program's own. They are kept beside what was read and written
//! again on saving, so that opening a worksheet in an older version loses nothing.
//!
//! A field belongs to the thing it was found in. It goes along when a region is
//! moved, copied or undone, and away when the region is deleted. In a list
//! inside a region (runs of a text, columns of a table) it stays as long as that
//! entry is unchanged: after a change nobody can tell what it would mean.
//!
//! Which fields are known is asked of the types themselves ([`fields_of`]), so
//! there is no list to forget a new field in.

use crate::worksheet::{Region, RegionKind, Section, Worksheet};
use serde::de::{DeserializeOwned, Error as _};
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use serde_json::{Map, Value};
use std::sync::{Arc, LazyLock};

/// What one object of the file holds: its fields, and the objects and lists of
/// objects among them.
pub(crate) struct Shape {
    fields: Vec<&'static str>,
    inner: Vec<(&'static str, Shape)>,
    lists: Vec<(&'static str, Shape)>,
    /// Written for an object that is left out when it says nothing special.
    usual: Value,
}

/// The names of the fields `T` reads.
pub fn fields_of<T: DeserializeOwned>() -> Vec<&'static str> {
    struct Ask<'a>(&'a mut Vec<&'static str>);
    impl<'de> Deserializer<'de> for Ask<'_> {
        type Error = serde_json::Error;
        fn deserialize_struct<V: serde::de::Visitor<'de>>(
            self,
            _: &'static str,
            fields: &'static [&'static str],
            _: V,
        ) -> Result<V::Value, Self::Error> {
            self.0.extend(fields);
            Err(Self::Error::custom("asked"))
        }
        fn deserialize_any<V: serde::de::Visitor<'de>>(
            self,
            _: V,
        ) -> Result<V::Value, Self::Error> {
            Err(Self::Error::custom("not an object"))
        }
        serde::forward_to_deserialize_any! {
            bool i8 i16 i32 i64 u8 u16 u32 u64 f32 f64 char str string bytes byte_buf option unit
            unit_struct newtype_struct seq tuple tuple_struct map enum identifier ignored_any
        }
    }
    let mut names = Vec::new();
    let _ = T::deserialize(Ask(&mut names));
    names
}

impl Shape {
    fn of<T: DeserializeOwned>() -> Self {
        let fields = fields_of::<T>();
        debug_assert!(!fields.is_empty(), "{}", std::any::type_name::<T>());
        Shape {
            fields,
            inner: Vec::new(),
            lists: Vec::new(),
            usual: Value::Object(Map::new()),
        }
    }

    /// `T`, written in full when it is left out.
    fn usual<T: DeserializeOwned + Serialize + Default>() -> Self {
        Shape {
            usual: as_written(&T::default()),
            ..Self::of::<T>()
        }
    }

    fn and(mut self, more: &[&'static str]) -> Self {
        self.fields.extend(more);
        self
    }

    fn inner(mut self, name: &'static str, shape: Shape) -> Self {
        debug_assert!(self.fields.contains(&name), "{name}");
        self.inner.push((name, shape));
        self
    }

    fn list(mut self, name: &'static str, shape: Shape) -> Self {
        debug_assert!(self.fields.contains(&name), "{name}");
        self.lists.push((name, shape));
        self
    }
}

/// The worksheet without its regions and sections, which look after themselves.
static SHEET: LazyLock<Shape> = LazyLock::new(|| {
    Shape::of::<Worksheet>()
        .and(&["app", "file_version"])
        .inner("format", Shape::usual::<crate::FormatOptions>())
        .inner(
            "page",
            Shape::usual::<crate::PageSetup>().inner("margins", Shape::usual::<crate::Margins>()),
        )
        .inner("report", Shape::usual::<crate::Report>())
        .inner(
            "text_default",
            Shape::usual::<crate::richtext::TextDefaults>(),
        )
});

static SECTION: LazyLock<Shape> = LazyLock::new(Shape::of::<Section>);

/// A region with each kind of content; the names are those in the file.
static REGIONS: LazyLock<Vec<(&'static str, Shape)>> = LazyLock::new(|| {
    use crate::richtext::{ParagraphStyle, TextFormat, TextStyle};
    let own = |fields: &[&'static str]| Shape {
        fields: fields.to_vec(),
        inner: Vec::new(),
        lists: Vec::new(),
        usual: Value::Object(Map::new()),
    };
    let run = Shape::of::<TextStyle>().and(&["start", "end"]);
    let format = Shape::usual::<TextFormat>()
        .list("runs", run)
        .list("paragraphs", Shape::of::<ParagraphStyle>());
    let plot = Shape::of::<crate::PlotSpec>()
        .inner("surface", Shape::usual::<crate::SurfaceOptions>())
        .inner("title_font", Shape::usual::<TextStyle>())
        .inner("number_font", Shape::usual::<TextStyle>());
    let table =
        Shape::of::<crate::table::TableFile>().list("columns", Shape::of::<crate::table::Column>());
    [
        ("math", own(&["source"])),
        ("text", own(&["text", "format"]).inner("format", format)),
        ("plot", plot),
        ("image", Shape::of::<crate::Picture>()),
        ("table", table),
    ]
    .into_iter()
    .map(|(name, kind)| {
        let region = Shape::of::<Region>().inner("kind", kind.and(&["type"]));
        (name, region)
    })
    .collect()
});

fn name_of(kind: &RegionKind) -> &'static str {
    match kind {
        RegionKind::Math { .. } => "math",
        RegionKind::Text { .. } => "text",
        RegionKind::Plot(_) => "plot",
        RegionKind::Image(_) => "image",
        RegionKind::Table(_) => "table",
    }
}

/// The unknown fields of one object, and of the objects in it.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Unknown {
    /// The object's `type`: its fields mean nothing for another one.
    kind: Option<Value>,
    fields: Map<String, Value>,
    inner: Vec<(&'static str, Unknown)>,
    /// Of an entry of a list: where it was, and what it said when it was read.
    entries: Vec<(&'static str, usize, Value, Unknown)>,
}

impl Unknown {
    fn is_empty(&self) -> bool {
        self.fields.is_empty() && self.inner.is_empty() && self.entries.is_empty()
    }

    /// What `raw` holds beyond `shape`.
    fn find(raw: &Value, shape: &Shape) -> Self {
        let mut out = Unknown {
            kind: raw.get("type").cloned(),
            ..Default::default()
        };
        let Value::Object(raw) = raw else {
            return out;
        };
        for (name, value) in raw {
            if !shape.fields.contains(&name.as_str()) {
                out.fields.insert(name.clone(), value.clone());
            }
        }
        for (name, shape) in &shape.inner {
            let found = raw.get(*name).map(|v| Self::find(v, shape));
            if let Some(u) = found.filter(|u| !u.is_empty()) {
                out.inner.push((name, u));
            }
        }
        for (name, shape) in &shape.lists {
            let entries = raw.get(*name).and_then(Value::as_array);
            for (i, v) in entries.into_iter().flatten().enumerate() {
                let u = Self::find(v, shape);
                if !u.is_empty() {
                    out.entries.push((name, i, Value::Null, u));
                }
            }
        }
        out
    }

    fn has_entries(&self) -> bool {
        !self.entries.is_empty() || self.inner.iter().any(|(_, u)| u.has_entries())
    }

    /// Note what the entries of lists say, as `written` has them.
    fn note_entries(&mut self, written: &Value) {
        for (name, i, said, u) in &mut self.entries {
            if let Some(v) = written.get(*name).and_then(|l| l.get(*i)) {
                *said = v.clone();
                u.note_entries(v);
            }
        }
        for (name, u) in &mut self.inner {
            if let Some(v) = written.get(*name) {
                u.note_entries(v);
            }
        }
    }

    /// Put the unknown fields back into `written`.
    fn put(&self, written: &mut Value, shape: &Shape) {
        let Value::Object(object) = written else {
            return;
        };
        if self.kind.as_ref() != object.get("type") {
            return;
        }
        for (name, value) in &self.fields {
            object.entry(name).or_insert_with(|| value.clone());
        }
        for (name, u) in &self.inner {
            if let Some((_, shape)) = shape.inner.iter().find(|(n, _)| n == name) {
                let value = object.entry(*name).or_insert_with(|| shape.usual.clone());
                u.put(value, shape);
            }
        }
        for (name, i, said, u) in &self.entries {
            let Some((_, shape)) = shape.lists.iter().find(|(n, _)| n == name) else {
                continue;
            };
            let Some(Value::Array(list)) = object.get_mut(*name) else {
                continue;
            };
            // still at its place, or the only one that says the same elsewhere
            let mut same = (0..list.len()).filter(|&k| list[k] == *said);
            let at = if list.get(*i) == Some(said) {
                Some(*i)
            } else {
                same.next().filter(|_| same.next().is_none())
            };
            if let Some(k) = at {
                u.put(&mut list[k], shape);
            }
        }
    }

    /// The names of the fields, with where they are.
    fn names(&self, before: &str, out: &mut Vec<String>) {
        out.extend(self.fields.keys().map(|n| format!("{before}{n}")));
        for (name, u) in &self.inner {
            u.names(&format!("{before}{name}."), out);
        }
        for (name, _, _, u) in &self.entries {
            u.names(&format!("{before}{name}."), out);
        }
    }
}

/// `v` as it is in a file. Not `to_value`, which writes the f32 0.1 as
/// 0.10000000149011612.
fn as_written<T: Serialize>(v: &T) -> Value {
    let text = serde_json::to_string(v).expect("a part of a worksheet always serializes");
    serde_json::from_str(&text).expect("what was just written is JSON")
}

/// `value` with its unknown fields, for writing.
struct With<'a, T>(&'a T, Option<(&'a Unknown, &'a Shape)>);

impl<T: Serialize> Serialize for With<'_, T> {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        match self.1 {
            None => self.0.serialize(s),
            Some((unknown, shape)) => {
                let mut v = as_written(self.0);
                unknown.put(&mut v, shape);
                v.serialize(s)
            }
        }
    }
}

/// Things in a list of the file that carry their own unknown fields.
pub(crate) trait Keeps: DeserializeOwned + Serialize {
    fn slot(&mut self) -> &mut Option<Arc<Unknown>>;
    fn kept(&self) -> Option<&Unknown>;
    fn shape(&self) -> &'static Shape;
    /// Why this cannot be read by this version, if it says so itself.
    fn refuse(_raw: &Value) -> Option<String> {
        None
    }
}

impl Keeps for Region {
    fn slot(&mut self) -> &mut Option<Arc<Unknown>> {
        &mut self.unknown
    }
    fn kept(&self) -> Option<&Unknown> {
        self.unknown.as_deref()
    }
    fn shape(&self) -> &'static Shape {
        let name = name_of(&self.kind);
        &REGIONS.iter().find(|(n, _)| *n == name).unwrap().1
    }
    fn refuse(raw: &Value) -> Option<String> {
        let kind = raw.get("kind")?.get("type")?.as_str()?;
        let known = REGIONS.iter().any(|(n, _)| *n == kind);
        (!known).then(|| format!("{UNKNOWN_KIND} `{kind}`"))
    }
}

impl Keeps for Section {
    fn slot(&mut self) -> &mut Option<Arc<Unknown>> {
        &mut self.unknown
    }
    fn kept(&self) -> Option<&Unknown> {
        self.unknown.as_deref()
    }
    fn shape(&self) -> &'static Shape {
        &SECTION
    }
}

const UNKNOWN_KIND: &str = "unknown kind of region";

/// Does the message of a failed reading say that the file is from a newer version?
pub(crate) fn is_from_newer(message: &str) -> bool {
    message.contains(UNKNOWN_KIND) || message.contains("unknown variant")
}

/// `#[serde(with = "…")]` for lists of regions and of sections.
pub(crate) mod list {
    use super::*;

    pub fn serialize<T: Keeps, S: Serializer>(list: &[T], s: S) -> Result<S::Ok, S::Error> {
        s.collect_seq(
            list.iter()
                .map(|item| With(item, item.kept().map(|u| (u, item.shape())))),
        )
    }

    pub fn deserialize<'de, T: Keeps, D: Deserializer<'de>>(d: D) -> Result<Vec<T>, D::Error> {
        let one = std::any::type_name::<T>().rsplit("::").next();
        let one = one.unwrap_or_default().to_lowercase();
        let raw = Vec::<Value>::deserialize(d)?;
        let read = |(i, raw): (usize, &Value)| {
            let fail = |e: String| D::Error::custom(format!("{one} {}: {e}", i + 1));
            if let Some(why) = T::refuse(raw) {
                return Err(fail(why));
            }
            let mut item = T::deserialize(raw).map_err(|e| fail(e.to_string()))?;
            let mut unknown = Unknown::find(raw, item.shape());
            if unknown.has_entries() {
                unknown.note_entries(&as_written(&item));
            }
            if !unknown.is_empty() {
                *item.slot() = Some(Arc::new(unknown));
            }
            Ok(item)
        };
        raw.iter().enumerate().map(read).collect()
    }
}

/// Regions outside a worksheet (on the clipboard): `#[serde(with = "engine::unknown::regions")]`.
pub mod regions {
    use super::*;

    pub fn serialize<S: Serializer>(list: &[Region], s: S) -> Result<S::Ok, S::Error> {
        list::serialize(list, s)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<Region>, D::Error> {
        list::deserialize(d)
    }
}

/// The unknown fields of the worksheet itself, and the version of its file.
pub(crate) fn of_sheet(raw: &Value) -> Option<Arc<Unknown>> {
    let unknown = Unknown::find(raw, &SHEET);
    (!unknown.is_empty()).then(|| Arc::new(unknown))
}

/// The worksheet as the object of a file, with `header` before it.
pub(crate) fn write_sheet<S: Serializer>(
    ws: &Worksheet,
    header: &[(&str, Value)],
    s: S,
) -> Result<S::Ok, S::Error> {
    use serde::ser::SerializeMap;
    // taken apart, so that a new field cannot be forgotten here
    let Worksheet {
        regions,
        format,
        sections,
        page,
        report,
        text_default,
        unknown,
        next_id: _,
        strict_names: _,
        base_dir: _,
        path: _,
        renumbered: _,
        file_version: _,
    } = ws;
    let inner = |name: &str| {
        let u = unknown.as_deref()?;
        let (_, u) = u.inner.iter().find(|(n, _)| *n == name)?;
        let (_, shape) = SHEET.inner.iter().find(|(n, _)| *n == name)?;
        Some((u, shape))
    };
    struct List<'a, T>(&'a [T]);
    impl<T: Keeps> Serialize for List<'_, T> {
        fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
            list::serialize(self.0, s)
        }
    }
    let mut map = s.serialize_map(None)?;
    for (name, value) in header {
        map.serialize_entry(name, value)?;
    }
    map.serialize_entry("regions", &List(regions))?;
    map.serialize_entry("format", &With(format, inner("format")))?;
    if !sections.is_empty() {
        map.serialize_entry("sections", &List(sections))?;
    }
    if !page.is_default() || inner("page").is_some() {
        map.serialize_entry("page", &With(page, inner("page")))?;
    }
    if !report.is_default() || inner("report").is_some() {
        map.serialize_entry("report", &With(report, inner("report")))?;
    }
    if !text_default.is_default() || inner("text_default").is_some() {
        map.serialize_entry("text_default", &With(text_default, inner("text_default")))?;
    }
    for (name, value) in unknown.iter().flat_map(|u| &u.fields) {
        map.serialize_entry(name, value)?;
    }
    map.end()
}

/// The names in `fields` that a region of this kind (`plot`, `table`, …) does
/// not have in a file, those of the objects in it too: `surface.glow`.
pub fn unknown_in(kind: &str, fields: &Value) -> Vec<String> {
    let mut out = Vec::new();
    if let Some((_, region)) = REGIONS.iter().find(|(n, _)| *n == kind) {
        Unknown::find(fields, &region.inner[0].1).names("", &mut out);
    }
    out
}

impl Worksheet {
    /// Names of the fields in the file that this version does not know, each
    /// once: `glow`, `regions.kind.surface.glow`. They are saved again.
    pub fn unknown_fields(&self) -> Vec<String> {
        let mut out = Vec::new();
        if let Some(u) = &self.unknown {
            u.names("", &mut out);
        }
        for s in &self.sections {
            if let Some(u) = &s.unknown {
                u.names("sections.", &mut out);
            }
        }
        for r in &self.regions {
            if let Some(u) = &r.unknown {
                u.names("regions.", &mut out);
            }
        }
        out.sort();
        out.dedup();
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::document::from_json;
    use std::collections::BTreeSet;

    const DOC: &str = include_str!("../../docs/FILE-FORMAT.md");

    /// Each object of the file: its heading in docs/FILE-FORMAT.md, its fields,
    /// and where it is in [`SAMPLE`].
    fn objects() -> Vec<(&'static str, &'static Shape, &'static str)> {
        let kind = |name: &str| {
            let (_, region) = REGIONS.iter().find(|(n, _)| *n == name).unwrap();
            &region.inner[0].1
        };
        let inner = |s: &'static Shape, name: &str| {
            let all = s.inner.iter().chain(&s.lists);
            &all.into_iter().find(|(n, _)| *n == name).unwrap().1
        };
        let (text, plot, table) = (kind("text"), kind("plot"), kind("table"));
        let format = inner(text, "format");
        vec![
            ("The file", &SHEET, ""),
            ("A region", &REGIONS[0].1, "/regions/0"),
            ("Type `math`", kind("math"), "/regions/0/kind"),
            ("Type `text`", text, "/regions/1/kind"),
            ("Text format", format, "/regions/1/kind/format"),
            (
                "A run",
                inner(format, "runs"),
                "/regions/1/kind/format/runs/0",
            ),
            (
                "A paragraph",
                inner(format, "paragraphs"),
                "/regions/1/kind/format/paragraphs/0",
            ),
            ("Type `plot`", plot, "/regions/2/kind"),
            ("Surface", inner(plot, "surface"), "/regions/2/kind/surface"),
            (
                "Font",
                inner(plot, "title_font"),
                "/regions/2/kind/title_font",
            ),
            ("Type `image`", kind("image"), "/regions/3/kind"),
            ("Type `table`", table, "/regions/4/kind"),
            (
                "A column",
                inner(table, "columns"),
                "/regions/4/kind/columns/0",
            ),
            ("Format", inner(&SHEET, "format"), "/format"),
            ("A section", &SECTION, "/sections/0"),
            ("Page", inner(&SHEET, "page"), "/page"),
            (
                "Margins",
                inner(inner(&SHEET, "page"), "margins"),
                "/page/margins",
            ),
            ("Report", inner(&SHEET, "report"), "/report"),
            (
                "Text_default",
                inner(&SHEET, "text_default"),
                "/text_default",
            ),
        ]
    }

    /// Every object with only the fields it needs.
    const SAMPLE: &str = r#"{"format": {}, "sections": [{"y": 0}], "report": {}, "text_default": {},
      "page": {"margins": {"top": 1, "bottom": 1, "left": 1, "right": 1}}, "regions": [
      {"id": 0, "x": 0, "y": 0, "kind": {"type": "math", "source": "1 ="}},
      {"id": 1, "x": 0, "y": 30, "kind": {"type": "text", "text": "ab",
        "format": {"runs": [{"start": 0, "end": 1}], "paragraphs": [{}]}}},
      {"id": 2, "x": 0, "y": 60, "kind": {"type": "plot", "traces": ["x"], "x_min": 0, "x_max": 1,
        "surface": {}, "title_font": {}}},
      {"id": 3, "x": 0, "y": 400, "kind": {"type": "image", "format": "png", "data": "", "width": 9,
        "height": 9}},
      {"id": 4, "x": 0, "y": 500, "kind": {"type": "table", "cells": [["1"]], "columns": [{}]}}]}"#;

    /// The rows under a heading of the document: field and default.
    fn rows(heading: &str) -> Vec<(&'static str, &'static str)> {
        let at = DOC
            .split("\n### ")
            .find(|part| part.lines().next().map(str::trim) == Some(heading))
            .unwrap_or_else(|| panic!("no heading {heading}"));
        at.lines()
            .take_while(|l| !l.starts_with("## "))
            .filter(|l| l.starts_with("| `"))
            .map(|l| {
                let mut cells = l.split('|').map(str::trim).skip(1);
                (
                    cells.next().unwrap().trim_matches('`'),
                    cells.next().unwrap(),
                )
            })
            .collect()
    }

    #[test]
    fn the_document_names_every_field_and_its_default() {
        let sample: Value = serde_json::from_str(SAMPLE).unwrap();
        let plain = from_json(SAMPLE).unwrap();
        assert!(plain.unknown_fields().is_empty());
        for (heading, shape, place) in objects() {
            let rows = rows(heading);
            let written: BTreeSet<&str> = rows.iter().map(|r| r.0).collect();
            let known: BTreeSet<&str> = shape.fields.iter().copied().collect();
            assert_eq!(written, known, "{heading}");
            for (field, default) in rows {
                let mut v = sample.clone();
                let object = v.pointer_mut(place).unwrap().as_object_mut().unwrap();
                let there = object.contains_key(field);
                if default == "required" {
                    assert!(there, "{heading}: {field}");
                    object.remove(field);
                    let e = from_json(&v.to_string()).map(|_| ()).unwrap_err();
                    let what = format!("missing field `{field}`");
                    assert!(e.contains(&what), "{heading}: {field}: {e}");
                } else if let Some(json) = default.strip_prefix('`') {
                    // written out, it is the same as left out
                    let value: Value = serde_json::from_str(json.trim_end_matches('`')).unwrap();
                    if there {
                        continue;
                    }
                    object.insert(field.into(), value);
                    let with = from_json(&v.to_string()).unwrap();
                    assert!(with.same_content(&plain), "{heading}: {field}");
                } else {
                    let anchor = default.split_once("](#").unwrap().1.trim_end_matches(')');
                    let headings = DOC.lines().filter_map(|l| l.strip_prefix("### "));
                    let mut anchors = headings.map(|h| h.to_lowercase().replace(' ', "-"));
                    assert!(anchors.any(|a| a == anchor), "{heading}: {anchor}");
                }
            }
        }
        // the example in the document is a worksheet
        let example = DOC.split("```json").nth(1).unwrap();
        let example = from_json(example.split("```").next().unwrap()).unwrap();
        assert!(example.regions.len() == 3 && example.unknown_fields().is_empty());
    }
}
