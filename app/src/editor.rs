//! Structured math editor (typing builds 2-D math: fractions, powers, roots).
//!
//! A formula being edited is a tree: a [`Row`] is a list of [`Node`]s, and
//! structures (fraction, power, root, |abs|) hold child rows called *slots*.
//! The [`Cursor`] points between two nodes of one row.
//!
//! Typing `/` turns the operand left of the cursor into a numerator, `^` opens
//! an exponent, `\` a square root, `|` an absolute value, `[` a matrix (or an
//! index after a name: `A[i]`), and Space (or Tab) leaves the current slot.
//! Inside a matrix, `,` moves to the next column and `;` to the next row,
//! adding one when needed. The worksheet still stores plain text: [`to_text`]
//! and [`from_text`] convert between the tree and the engine's syntax.
//!
//! This module has no GUI code, so all editing behaviour is unit-tested.

use engine::{BinOp, Expr, ExprKind, Stmt, UnOp, parse_statement};

#[derive(Clone, Debug, PartialEq)]
pub enum Node {
    Char(char),
    /// numerator, denominator
    Frac(Row, Row),
    /// exponent of whatever is left of it
    Sup(Row),
    Sqrt(Row),
    /// index, radicand
    Root(Row, Row),
    Abs(Row),
    /// Matrix cells, row by row.
    Matrix {
        rows: usize,
        cols: usize,
        cells: Vec<Row>,
    },
    /// Index written as a subscript: `A[i, j]`.
    Index(Row),
    /// A Σ or Π: the index, from, to (over the sign), the term.
    Big(char, [Row; 4]),
}

/// The slots of [`Node::Big`].
pub const FROM: usize = 1;
pub const TO: usize = 2;
pub const TERM: usize = 3;

pub type Row = Vec<Node>;

impl Node {
    pub fn slot_count(&self) -> usize {
        match self {
            Node::Char(_) => 0,
            Node::Frac(..) | Node::Root(..) => 2,
            Node::Sup(_) | Node::Sqrt(_) | Node::Abs(_) | Node::Index(_) => 1,
            Node::Matrix { cells, .. } => cells.len(),
            Node::Big(..) => 4,
        }
    }

    pub fn slot(&self, s: usize) -> &Row {
        match (self, s) {
            (Node::Frac(a, _) | Node::Root(a, _), 0) => a,
            (Node::Frac(_, b) | Node::Root(_, b), _) => b,
            (Node::Sup(a) | Node::Sqrt(a) | Node::Abs(a) | Node::Index(a), _) => a,
            (Node::Matrix { cells, .. }, s) => &cells[s],
            (Node::Big(_, parts), s) => &parts[s],
            (Node::Char(_), _) => unreachable!("characters have no slots"),
        }
    }

    fn slot_mut(&mut self, s: usize) -> &mut Row {
        match (self, s) {
            (Node::Frac(a, _) | Node::Root(a, _), 0) => a,
            (Node::Frac(_, b) | Node::Root(_, b), _) => b,
            (Node::Sup(a) | Node::Sqrt(a) | Node::Abs(a) | Node::Index(a), _) => a,
            (Node::Matrix { cells, .. }, s) => &mut cells[s],
            (Node::Big(_, parts), s) => &mut parts[s],
            (Node::Char(_), _) => unreachable!("characters have no slots"),
        }
    }

    /// A Σ (`∑`) or Π (`∏`) with four empty places.
    pub fn big(sign: char) -> Node {
        Node::Big(sign, Default::default())
    }

    /// An empty `rows`×`cols` matrix.
    pub fn matrix(rows: usize, cols: usize) -> Node {
        Node::Matrix {
            rows,
            cols,
            cells: vec![Vec::new(); rows * cols],
        }
    }

    fn is_empty_structure(&self) -> bool {
        self.slot_count() > 0 && (0..self.slot_count()).all(|s| self.slot(s).is_empty())
    }
}

/// Position between nodes: `path` leads from the top row into nested slots as
/// `(node index, slot index)` pairs, `idx` is the gap inside that row.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Cursor {
    pub path: Vec<(usize, usize)>,
    pub idx: usize,
}

/// Characters that belong to a name or number (an operand for `/`).
/// LaTeX-style names typed after `\`: `\delta` → δ, `\Phi` → Φ.
pub const GREEK: &[(&str, char)] = &[
    ("alpha", 'α'),
    ("beta", 'β'),
    ("gamma", 'γ'),
    ("delta", 'δ'),
    ("epsilon", 'ε'),
    ("varepsilon", 'ϵ'),
    ("zeta", 'ζ'),
    ("eta", 'η'),
    ("theta", 'θ'),
    ("vartheta", 'ϑ'),
    ("iota", 'ι'),
    ("kappa", 'κ'),
    ("lambda", 'λ'),
    ("mu", 'μ'),
    ("nu", 'ν'),
    ("xi", 'ξ'),
    ("omicron", 'ο'),
    ("pi", 'π'),
    ("varpi", 'ϖ'),
    ("rho", 'ρ'),
    ("varrho", 'ϱ'),
    ("sigma", 'σ'),
    ("varsigma", 'ς'),
    ("tau", 'τ'),
    ("upsilon", 'υ'),
    ("phi", 'φ'),
    ("varphi", 'ϕ'),
    ("chi", 'χ'),
    ("psi", 'ψ'),
    ("omega", 'ω'),
    ("Alpha", 'Α'),
    ("Beta", 'Β'),
    ("Gamma", 'Γ'),
    ("Delta", 'Δ'),
    ("Epsilon", 'Ε'),
    ("Zeta", 'Ζ'),
    ("Eta", 'Η'),
    ("Theta", 'Θ'),
    ("Iota", 'Ι'),
    ("Kappa", 'Κ'),
    ("Lambda", 'Λ'),
    ("Mu", 'Μ'),
    ("Nu", 'Ν'),
    ("Xi", 'Ξ'),
    ("Omicron", 'Ο'),
    ("Pi", 'Π'),
    ("Rho", 'Ρ'),
    ("Sigma", 'Σ'),
    ("Tau", 'Τ'),
    ("Upsilon", 'Υ'),
    ("Phi", 'Φ'),
    ("Chi", 'Χ'),
    ("Psi", 'Ψ'),
    ("Omega", 'Ω'),
];

/// Commands besides the Greek letters.
type Command = (&'static str, fn() -> Node);

const COMMANDS: &[Command] = &[
    ("sqrt", || Node::Sqrt(Vec::new())),
    ("sum", || Node::big('∑')),
    ("prod", || Node::big('∏')),
];

pub fn is_operand_char(c: char) -> bool {
    c.is_alphanumeric() || matches!(c, '.' | '_' | '\'')
}

fn row_at<'a>(root: &'a Row, path: &[(usize, usize)]) -> &'a Row {
    path.iter().fold(root, |r, &(i, s)| r[i].slot(s))
}

fn row_at_mut<'a>(root: &'a mut Row, path: &[(usize, usize)]) -> &'a mut Row {
    let mut r = root;
    for &(i, s) in path {
        r = r[i].slot_mut(s);
    }
    r
}

/// Index of the `(` matching the `)` at `close`, if any.
fn matching_open(row: &Row, close: usize) -> Option<usize> {
    let mut depth = 0;
    for k in (0..=close).rev() {
        match row[k] {
            Node::Char(')') => depth += 1,
            Node::Char('(') => {
                depth -= 1;
                if depth == 0 {
                    return Some(k);
                }
            }
            _ => {}
        }
    }
    None
}

/// Index of the `)` matching the `(` at `open`, if any.
pub fn matching_close(row: &[Node], open: usize) -> Option<usize> {
    let mut depth = 0;
    for (k, n) in row.iter().enumerate().skip(open) {
        match n {
            Node::Char('(') => depth += 1,
            Node::Char(')') => {
                depth -= 1;
                if depth == 0 {
                    return Some(k);
                }
            }
            _ => {}
        }
    }
    None
}

/// Start of the operand that ends at `end` (exclusive): a name/number, a
/// parenthesised group (with its function name), a structure, `x^2`, `n!`.
fn operand_start(row: &Row, end: usize) -> usize {
    if end == 0 {
        return 0;
    }
    match &row[end - 1] {
        Node::Sup(_) | Node::Index(_) => operand_start(row, end - 1),
        Node::Char('!') => operand_start(row, end - 1),
        Node::Char(')') => match matching_open(row, end - 1) {
            Some(mut k) => {
                while k > 0 && matches!(row[k - 1], Node::Char(c) if is_operand_char(c)) {
                    k -= 1;
                }
                k
            }
            None => end,
        },
        Node::Char(c) if is_operand_char(*c) => {
            let mut k = end;
            while k > 0 && matches!(row[k - 1], Node::Char(c) if is_operand_char(c)) {
                k -= 1;
            }
            k
        }
        Node::Char(_) => end,
        _ => end - 1,
    }
}

#[derive(Clone, Debug)]
pub struct Editor {
    /// Worksheet region being edited.
    pub region: u64,
    pub row: Row,
    pub cursor: Cursor,
    /// Definitions in force above the region (to tell a new name from a known one).
    pub context: Option<std::rc::Rc<engine::Env>>,
    /// The caret is right after an automatic `:=`: typing `=` again makes it a plain `=`.
    pub auto_assign: bool,
    /// Where an automatic `:=` was put (top-level index of its `:`), for the note.
    auto_at: Option<usize>,
    /// Other end of the selection (the caret is one end), if any.
    pub anchor: Option<Cursor>,
}

/// A selected range: nodes `start..end` of the row at `path`. Always whole
/// structures: a selection that leaves a fraction, root or matrix takes all of it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Selection {
    pub path: Vec<(usize, usize)>,
    pub start: usize,
    pub end: usize,
}

/// Words that start a statement, followed by a space.
const KEYWORDS: [&str; 2] = ["unit", "include"];

impl Editor {
    pub fn new(region: u64, source: &str) -> Self {
        let row = from_text(source);
        let idx = row.len();
        Self {
            region,
            row,
            cursor: Cursor {
                path: Vec::new(),
                idx,
            },
            context: None,
            auto_assign: false,
            auto_at: None,
            anchor: None,
        }
    }

    pub fn source(&self) -> String {
        to_text(&self.row)
    }

    fn current(&self) -> &Row {
        row_at(&self.row, &self.cursor.path)
    }

    fn current_mut(&mut self) -> &mut Row {
        row_at_mut(&mut self.row, &self.cursor.path)
    }

    /// True if `c` points to a position in the tree as it is now.
    fn valid(&self, c: &Cursor) -> bool {
        let mut r = &self.row;
        for &(i, s) in &c.path {
            match r.get(i) {
                Some(n) if s < n.slot_count() => r = n.slot(s),
                _ => return false,
            }
        }
        c.idx <= r.len()
    }

    /// Set the cursor if it points to a valid position.
    pub fn set_cursor(&mut self, c: Cursor) {
        if self.valid(&c) {
            self.cursor = c;
            self.auto_assign = false;
            self.anchor = None;
        }
    }

    // ── Selection ────────────────────────────────────────────────────

    /// The selected range, if the selection is not empty.
    pub fn selection(&self) -> Option<Selection> {
        let a = self.anchor.as_ref().filter(|a| self.valid(a))?;
        let c = &self.cursor;
        let k = a
            .path
            .iter()
            .zip(&c.path)
            .take_while(|(x, y)| x == y)
            .count();
        // each end's span in the common row: a gap, or the whole node it is inside
        let span = |p: &Cursor| match p.path.get(k) {
            None => (p.idx, p.idx),
            Some(&(n, _)) => (n, n + 1),
        };
        let (sa, sc) = (span(a), span(c));
        let path = a.path[..k].to_vec();
        let (mut start, mut end) = (sa.0.min(sc.0), sa.1.max(sc.1));
        // part of a name with a subscript (`b_t` of `b_top`): the whole name
        let row = row_at(&self.row, &path);
        let name = |n: &Node| matches!(n, Node::Char(c) if c.is_alphanumeric() || *c == '_');
        if row[start..end].contains(&Node::Char('_')) && row[start..end].iter().all(name) {
            while start > 0 && name(&row[start - 1]) {
                start -= 1;
            }
            while end < row.len() && name(&row[end]) {
                end += 1;
            }
        }
        // a power or index without what it belongs to (`³` of `h³`): take that too
        if start < end && matches!(row.get(start), Some(Node::Sup(_) | Node::Index(_))) {
            start = operand_start(row, start);
        }
        (start < end).then_some(Selection { path, start, end })
    }

    /// Start (or keep) a selection at the caret before moving it with Shift.
    pub fn begin_select(&mut self) {
        if self.anchor.is_none() {
            self.anchor = Some(self.cursor.clone());
        }
    }

    /// Move the caret without dropping the selection (mouse drag, Shift+click).
    pub fn extend_to(&mut self, c: Cursor) {
        self.begin_select();
        let anchor = self.anchor.take();
        self.set_cursor(c);
        self.anchor = anchor;
    }

    /// Select `sel` (the caret goes to its end).
    pub fn select(&mut self, sel: &Selection) {
        self.anchor = Some(Cursor {
            path: sel.path.clone(),
            idx: sel.start,
        });
        self.cursor = Cursor {
            path: sel.path.clone(),
            idx: sel.end,
        };
    }

    pub fn select_all(&mut self) {
        self.select(&Selection {
            path: Vec::new(),
            start: 0,
            end: self.row.len(),
        });
    }

    /// Shift+↑ / Shift+↓: the whole structure around the selection (or caret),
    /// then the whole formula.
    pub fn select_grow(&mut self) {
        let (path, whole) = match self.selection() {
            Some(s) => {
                let len = row_at(&self.row, &s.path).len();
                (s.path.clone(), s.start == 0 && s.end == len)
            }
            None => (self.cursor.path.clone(), false),
        };
        // the whole formula is selected already: nothing bigger
        if whole && path.is_empty() {
            return;
        }
        match path.split_last() {
            Some((&(ni, _), parent)) => self.select(&Selection {
                path: parent.to_vec(),
                start: ni,
                end: ni + 1,
            }),
            None => self.select_all(),
        }
    }

    /// Double-click: the name or number at the caret (or the node beside it).
    pub fn select_word(&mut self) {
        let row = self.current();
        let idx = self.cursor.idx;
        let part = |n: Option<&Node>| matches!(n, Some(Node::Char(c)) if is_operand_char(*c));
        let (mut a, mut b) = (idx, idx);
        while a > 0 && part(row.get(a - 1)) {
            a -= 1;
        }
        while part(row.get(b)) {
            b += 1;
        }
        if a == b {
            if b < row.len() {
                b += 1;
            } else {
                a = a.saturating_sub(1);
            }
        }
        let path = self.cursor.path.clone();
        if a < b {
            self.select(&Selection {
                path,
                start: a,
                end: b,
            });
        }
    }

    /// The selected nodes.
    pub fn selected_nodes(&self) -> Option<Row> {
        let s = self.selection()?;
        Some(row_at(&self.row, &s.path)[s.start..s.end].to_vec())
    }

    /// The selection as engine text, for the clipboard.
    pub fn selected_text(&self) -> Option<String> {
        self.selected_nodes()
            .map(|r| row_text(&r).trim().to_string())
    }

    /// Remove the selected nodes; the caret goes where they were. Returns them.
    pub fn delete_selection(&mut self) -> Option<Row> {
        let s = self.selection()?;
        self.anchor = None;
        self.auto_assign = false;
        let taken: Row = row_at_mut(&mut self.row, &s.path)
            .drain(s.start..s.end)
            .collect();
        self.cursor = Cursor {
            path: s.path,
            idx: s.start,
        };
        Some(taken)
    }

    /// Insert nodes at the caret (replacing the selection).
    pub fn insert_nodes(&mut self, nodes: Row) {
        self.delete_selection();
        let idx = self.cursor.idx;
        let n = nodes.len();
        self.current_mut().splice(idx..idx, nodes);
        self.cursor.idx = idx + n;
    }

    /// Paste text: a formula piece keeps its structure (fractions stay fractions).
    pub fn paste_text(&mut self, text: &str) {
        let text = text.replace(['\n', '\r'], "");
        if self.is_blank() && self.anchor.is_none() {
            // a whole formula into an empty region: typed, so "A=5" defines A
            self.type_str(&text);
        } else {
            self.insert_nodes(from_text(text.trim()));
        }
    }

    /// A key typed with a selection: `/` `^` `(` `√` `|` wrap it, anything else
    /// replaces it. Returns true when the key was used up.
    fn type_over_selection(&mut self, c: char) -> bool {
        let Some(nodes) = self.delete_selection() else {
            return false;
        };
        let wrapped = |nodes: Row| {
            let mut r = vec![Node::Char('(')];
            r.extend(nodes);
            r.push(Node::Char(')'));
            r
        };
        match c {
            '/' | '÷' => self.insert_structure(Node::Frac(nodes, Vec::new()), 1),
            '^' => {
                let base = if is_atomic(&nodes) {
                    nodes
                } else {
                    wrapped(nodes)
                };
                self.insert_nodes(base);
                self.insert_structure(Node::Sup(Vec::new()), 0);
            }
            '(' => self.insert_nodes(wrapped(nodes)),
            '√' | '\\' => {
                let n = nodes.len();
                self.insert_structure(Node::Sqrt(nodes), 0);
                self.cursor.idx = n;
            }
            '|' => {
                let n = nodes.len();
                self.insert_structure(Node::Abs(nodes), 0);
                self.cursor.idx = n;
            }
            _ => return false,
        }
        true
    }

    /// Arrow without Shift while something is selected: the caret goes to that
    /// end of the selection. Returns true when there was a selection.
    pub fn collapse(&mut self, to_end: bool) -> bool {
        let Some(s) = self.selection() else {
            self.anchor = None;
            return false;
        };
        self.anchor = None;
        self.cursor = Cursor {
            path: s.path,
            idx: if to_end { s.end } else { s.start },
        };
        true
    }

    // ── Typing ───────────────────────────────────────────────────────

    /// True if the caret is right after something that is not a number, operator
    /// or opening bracket (a name, `)`, a fraction…), so a unit needs a `*`.
    pub fn after_operand(&self) -> bool {
        let row = row_at(&self.row, &self.cursor.path);
        match self.cursor.idx.checked_sub(1).and_then(|i| row.get(i)) {
            None => false,
            Some(Node::Char(c)) => {
                !(c.is_ascii_digit()
                    || matches!(
                        c,
                        '.' | '=' | '+' | '-' | '*' | '/' | '(' | ',' | '<' | '>' | ' ' | ':'
                    ))
            }
            Some(_) => true,
        }
    }

    pub fn type_str(&mut self, s: &str) {
        for c in s.chars() {
            if !c.is_control() {
                self.type_char(c);
            }
        }
    }

    pub fn type_char(&mut self, c: char) {
        if self.selection().is_some() && self.type_over_selection(c) {
            return;
        }
        self.anchor = None;
        let after_auto = std::mem::take(&mut self.auto_assign);
        // a file name in quotes: every character as typed (`/` is no fraction)
        if self.inside_text() {
            self.insert_char(c);
            return;
        }
        if self.command_char(c) {
            return;
        }
        if c == '=' && self.cursor.path.is_empty() {
            let idx = self.cursor.idx;
            if after_auto && idx >= 2 {
                // "=" again right after an automatic ":=": a plain "=" after all
                self.row.remove(idx - 2);
                self.cursor.idx -= 1;
                self.auto_at = None;
                return;
            }
            if self.definition_head().is_some_and(|name| {
                !self
                    .context
                    .as_ref()
                    .is_some_and(|env| env.is_defined(&name))
            }) {
                // a new name (a unit name too: it becomes a variable) (or f(x) of a new f): "=" means define
                self.row
                    .splice(idx..idx, [Node::Char(':'), Node::Char('=')]);
                self.cursor.idx += 2;
                self.auto_assign = true;
                self.auto_at = Some(idx);
                return;
            }
        }
        // "->" becomes the symbolic arrow
        let idx = self.cursor.idx;
        if c == '>' && idx > 0 && self.current()[idx - 1] == Node::Char('-') {
            self.current_mut()[idx - 1] = Node::Char('→');
            return;
        }
        match c {
            '/' | '÷' => self.insert_fraction(),
            '^' => self.insert_structure(Node::Sup(Vec::new()), 0),
            // `\` starts a command (`\delta`); see command_char
            '\\' => self.insert_char('\\'),
            '√' => self.insert_structure(Node::Sqrt(Vec::new()), 0),
            '∑' | '∏' => self.insert_structure(Node::big(c), 0),
            // "k = 1" under a Σ: from the index on to where it starts
            '=' if self.big_slot() == Some(0) => self.exit_right(),
            '|' => self.insert_structure(Node::Abs(Vec::new()), 0),
            '[' if self.after_operand() => self.insert_structure(Node::Index(Vec::new()), 0),
            '[' => self.insert_structure(Node::matrix(1, 1), 0),
            ']' if !self.cursor.path.is_empty() => self.exit_right(),
            ',' if self.in_matrix_cell() => self.matrix_next(false),
            ';' if self.in_matrix_cell() => self.matrix_next(true),
            // `unit tonf := 9.80665 kN`, `include "file"`: a region keeps this space
            ' ' if (self.cursor.path.is_empty()
                && self.cursor.idx == self.word_before_cursor().chars().count()
                && KEYWORDS.contains(&self.word_before_cursor().as_str())) =>
            {
                self.insert_char(' ')
            }
            ' ' => self.exit_right(),
            '(' => {
                // Typing "sqrt(" or "abs(" becomes the 2-D structure directly.
                for (name, node) in [
                    ("sqrt", Node::Sqrt(Vec::new())),
                    ("abs", Node::Abs(Vec::new())),
                ] {
                    if self.word_before_cursor() == name {
                        let idx = self.cursor.idx;
                        self.current_mut().drain(idx - name.len()..idx);
                        self.cursor.idx -= name.len();
                        self.insert_structure(node, 0);
                        return;
                    }
                }
                self.insert_char('(');
            }
            // ')' with nothing to close inside a slot (e.g. after "sqrt(9") leaves the slot.
            ')' if !self.cursor.path.is_empty() && !self.has_open_paren() => self.exit_right(),
            _ => self.insert_char(c),
        }
    }

    /// The name being defined when the row so far is `name` or `name(a, b)` and
    /// nothing follows the caret (where `=` would really mean `:=`).
    fn definition_head(&self) -> Option<String> {
        if self.cursor.idx != self.row.len() {
            return None;
        }
        let text: String = self
            .row
            .iter()
            .map(|n| {
                if let Node::Char(c) = n {
                    Some(*c)
                } else {
                    None
                }
            })
            .collect::<Option<_>>()?;
        let is_name = |s: &str| {
            let mut cs = s.chars();
            cs.next().is_some_and(char::is_alphabetic)
                && cs.all(|c| is_operand_char(c) && c != '.' && c != '\'')
        };
        let text = text.trim();
        if is_name(text) {
            return Some(text.to_string());
        }
        let (name, rest) = text.split_once('(')?;
        let params = rest.strip_suffix(')')?;
        let ok = is_name(name)
            && (params.trim().is_empty() || params.split(',').all(|p| is_name(p.trim())));
        ok.then(|| name.to_string())
    }

    /// The name being typed: the letters, digits and `_` just before the caret,
    /// starting with a letter (`B_to`, `kN` in `12kN`), when the caret is at its
    /// end. Also says whether it follows a number (then it is a unit).
    pub fn word_at_caret(&self) -> Option<(String, bool)> {
        let row = self.current();
        let idx = self.cursor.idx;
        let part =
            |n: Option<&Node>| matches!(n, Some(Node::Char(c)) if c.is_alphanumeric() || *c == '_');
        if part(row.get(idx)) {
            return None;
        }
        let mut a = idx;
        while a > 0 && part(row.get(a - 1)) {
            a -= 1;
        }
        // "12kN": the name starts after the number
        while a < idx && matches!(row.get(a), Some(Node::Char(c)) if c.is_ascii_digit()) {
            a += 1;
        }
        if a == idx || !matches!(row.get(a), Some(Node::Char(c)) if c.is_alphabetic()) {
            return None;
        }
        let word: String = row[a..idx]
            .iter()
            .map(|n| if let Node::Char(c) = n { *c } else { ' ' })
            .collect();
        let mut k = a;
        while k > 0 && matches!(row.get(k - 1), Some(Node::Char(' '))) {
            k -= 1;
        }
        let after_number = k > 0
            && matches!(row.get(k - 1), Some(Node::Char(c)) if c.is_ascii_digit() || *c == '.');
        Some((word, after_number))
    }

    /// Replace the name before the caret (see [`Self::word_at_caret`]) by `name`.
    pub fn complete_word(&mut self, name: &str) {
        let Some((word, _)) = self.word_at_caret() else {
            return;
        };
        let idx = self.cursor.idx;
        let start = idx - word.chars().count();
        let row = self.current_mut();
        row.splice(start..idx, name.chars().map(Node::Char));
        self.cursor.idx = start + name.chars().count();
        self.auto_assign = false;
    }

    /// Nothing typed yet.
    pub fn is_blank(&self) -> bool {
        self.row.is_empty() && self.cursor.path.is_empty()
    }

    /// The row is one plain word (letters only, caret at its end) that is not a
    /// name in use: a space after it starts a sentence, so the region becomes text.
    pub fn plain_word(&self) -> Option<String> {
        if !self.cursor.path.is_empty() || self.cursor.idx != self.row.len() || self.row.is_empty()
        {
            return None;
        }
        let word: String = self
            .row
            .iter()
            .map(|n| match n {
                Node::Char(c) if c.is_alphabetic() => Some(*c),
                _ => None,
            })
            .collect::<Option<_>>()?;
        let known = KEYWORDS.contains(&word.as_str())
            || self.context.as_ref().is_some_and(|env| env.is_known(&word));
        (!known).then_some(word)
    }

    /// `include ` followed by `next`, which starts no file name: a sentence
    /// after all ("include the self-weight"). Returns what was typed so far.
    pub fn include_sentence(&self, next: &str) -> Option<String> {
        let typed: String = self
            .row
            .iter()
            .map(|n| if let Node::Char(c) = n { *c } else { '\u{0}' })
            .collect();
        (typed == "include "
            && self.cursor.idx == self.row.len()
            && next.starts_with(char::is_alphanumeric))
        .then_some(typed)
    }

    /// True while an automatic `:=` typed in this edit is still there (show the note).
    pub fn assign_note(&self) -> bool {
        self.auto_at.is_some_and(|i| {
            self.row.get(i) == Some(&Node::Char(':'))
                && self.row.get(i + 1) == Some(&Node::Char('='))
        })
    }

    /// Position of the `\` of a command being typed (`\del|`), if any.
    fn pending_command(&self) -> Option<usize> {
        let row = self.current();
        let mut k = self.cursor.idx;
        while k > 0 && matches!(row[k - 1], Node::Char(c) if c.is_ascii_alphabetic()) {
            k -= 1;
        }
        (k > 0 && row[k - 1] == Node::Char('\\')).then(|| k - 1)
    }

    /// Typing after `\`: a complete Greek name becomes the letter at once and
    /// `\sqrt` a square root; letters that may still form a name are kept; any
    /// other key turns `\…` into a square root holding what was typed after
    /// the `\` (as `\` alone did before), then is typed as usual.
    /// Returns true when `c` was used up.
    fn command_char(&mut self, c: char) -> bool {
        let Some(start) = self.pending_command() else {
            return false;
        };
        let idx = self.cursor.idx;
        let name: String = self.current()[start + 1..idx]
            .iter()
            .filter_map(|n| {
                if let Node::Char(c) = n {
                    Some(*c)
                } else {
                    None
                }
            })
            .collect();
        if c.is_ascii_alphabetic() {
            let word = format!("{name}{c}");
            if let Some(&(_, letter)) = GREEK.iter().find(|(n, _)| *n == word) {
                self.current_mut().splice(start..idx, [Node::Char(letter)]);
                self.cursor.idx = start + 1;
                return true;
            }
            if let Some((_, node)) = COMMANDS.iter().find(|(n, _)| *n == word) {
                self.current_mut().drain(start..idx);
                self.cursor.idx = start;
                self.insert_structure(node(), 0);
                return true;
            }
            if GREEK
                .iter()
                .map(|(n, _)| *n)
                .chain(COMMANDS.iter().map(|(n, _)| *n))
                .any(|n| n.starts_with(&word))
            {
                self.insert_char(c);
                return true;
            }
        }
        // not a command: √ of what followed the `\`
        let inner: Row = self.current_mut().drain(start..idx).skip(1).collect();
        let n = inner.len();
        self.cursor.idx = start;
        self.insert_structure(Node::Sqrt(inner), 0);
        self.cursor.idx = n;
        false
    }

    /// True when the caret is at the top level of a matrix cell (not inside f(…)).
    fn in_matrix_cell(&self) -> bool {
        self.matrix_depth().is_some()
            && self.matrix_depth() == self.cursor.path.len().checked_sub(1)
            && !self.has_open_paren()
    }

    /// Path depth of the innermost matrix around the caret.
    fn matrix_depth(&self) -> Option<usize> {
        (0..self.cursor.path.len()).rev().find(|&d| {
            let (ni, _) = self.cursor.path[d];
            matches!(
                row_at(&self.row, &self.cursor.path[..d])[ni],
                Node::Matrix { .. }
            )
        })
    }

    /// The innermost matrix around the caret, and the caret's (row, column) in it.
    fn matrix_at(&mut self) -> Option<(usize, &mut Node, usize, usize)> {
        let d = self.matrix_depth()?;
        let (ni, s) = self.cursor.path[d];
        let node = &mut row_at_mut(&mut self.row, &self.cursor.path[..d])[ni];
        let Node::Matrix { cols, .. } = node else {
            return None;
        };
        let (r, c) = (s / *cols, s % *cols);
        Some((d, node, r, c))
    }

    fn goto_cell(&mut self, depth: usize, r: usize, c: usize) {
        let ni = self.cursor.path[depth].0;
        let parent = row_at(&self.row, &self.cursor.path[..depth]);
        if let Node::Matrix { cols, .. } = &parent[ni] {
            let s = r * cols + c;
            self.cursor.path.truncate(depth);
            self.cursor.path.push((ni, s));
            self.cursor.idx = 0;
        }
    }

    /// `,` → next column, `;` → first column of the next row; adds one at the end.
    fn matrix_next(&mut self, next_row: bool) {
        let Some((d, _, r, c)) = self.matrix_at() else {
            return;
        };
        let (rows, cols) = self.matrix_size(d);
        if next_row {
            if r + 1 >= rows {
                self.matrix_insert(true, rows);
            }
            self.goto_cell(d, r + 1, 0);
        } else {
            if c + 1 >= cols {
                self.matrix_insert(false, cols);
            }
            self.goto_cell(d, r, c + 1);
        }
    }

    fn matrix_size(&self, depth: usize) -> (usize, usize) {
        let ni = self.cursor.path[depth].0;
        match &row_at(&self.row, &self.cursor.path[..depth])[ni] {
            Node::Matrix { rows, cols, .. } => (*rows, *cols),
            _ => (0, 0),
        }
    }

    /// Insert an empty row (or column) at position `at` of the innermost matrix.
    /// The caret stays in the same cell.
    fn matrix_insert(&mut self, row: bool, at: usize) {
        let Some((d, node, r, c)) = self.matrix_at() else {
            return;
        };
        let Node::Matrix { rows, cols, cells } = node else {
            return;
        };
        if row {
            for k in 0..*cols {
                cells.insert(at * *cols + k, Vec::new());
            }
            *rows += 1;
        } else {
            for k in (0..*rows).rev() {
                cells.insert(k * *cols + at, Vec::new());
            }
            *cols += 1;
        }
        let (r, c) = (
            if row && at <= r { r + 1 } else { r },
            if !row && at <= c { c + 1 } else { c },
        );
        let idx = self.cursor.idx;
        self.goto_cell(d, r, c);
        self.cursor.idx = idx;
    }

    /// Ribbon commands: add a row below / a column right of the caret's cell.
    pub fn matrix_add(&mut self, row: bool) -> bool {
        let Some((d, _, r, c)) = self.matrix_at() else {
            return false;
        };
        self.matrix_insert(row, if row { r + 1 } else { c + 1 });
        if row {
            self.goto_cell(d, r + 1, c)
        } else {
            self.goto_cell(d, r, c + 1)
        }
        true
    }

    /// Ribbon commands: delete the caret's row / column (the last one removes the matrix).
    pub fn matrix_remove(&mut self, row: bool) -> bool {
        let Some((d, node, r, c)) = self.matrix_at() else {
            return false;
        };
        let Node::Matrix { rows, cols, cells } = node else {
            return false;
        };
        if (row && *rows == 1) || (!row && *cols == 1) {
            let ni = self.cursor.path[d].0;
            self.cursor.path.truncate(d);
            row_at_mut(&mut self.row, &self.cursor.path).remove(ni);
            self.cursor.idx = ni;
            return true;
        }
        if row {
            cells.drain(r * *cols..(r + 1) * *cols);
            *rows -= 1;
        } else {
            for k in (0..*rows).rev() {
                cells.remove(k * *cols + c);
            }
            *cols -= 1;
        }
        let (rows, cols) = (*rows, *cols);
        self.goto_cell(d, r.min(rows - 1), c.min(cols - 1));
        true
    }

    /// The slot of a Σ or Π the caret is in.
    fn big_slot(&self) -> Option<usize> {
        let (&(ni, s), parent) = self.cursor.path.split_last()?;
        matches!(row_at(&self.row, parent)[ni], Node::Big(..)).then_some(s)
    }

    fn has_open_paren(&self) -> bool {
        let mut depth = 0i32;
        for n in &self.current()[..self.cursor.idx] {
            match n {
                Node::Char('(') => depth += 1,
                Node::Char(')') => depth -= 1,
                _ => {}
            }
        }
        depth > 0
    }

    /// True inside `"…"` (a file name), where a space is kept.
    fn inside_text(&self) -> bool {
        let row = self.current();
        row[..self.cursor.idx]
            .iter()
            .filter(|n| matches!(n, Node::Char('"')))
            .count()
            % 2
            == 1
    }

    fn word_before_cursor(&self) -> String {
        let row = self.current();
        let mut k = self.cursor.idx;
        while k > 0 && matches!(row[k - 1], Node::Char(c) if is_operand_char(c)) {
            k -= 1;
        }
        row[k..self.cursor.idx]
            .iter()
            .map(|n| if let Node::Char(c) = n { *c } else { ' ' })
            .collect()
    }

    fn insert_char(&mut self, c: char) {
        let idx = self.cursor.idx;
        self.current_mut().insert(idx, Node::Char(c));
        self.cursor.idx += 1;
    }

    /// Insert a structure and put the cursor at the start of slot `slot`.
    pub fn insert_structure(&mut self, node: Node, slot: usize) {
        let idx = self.cursor.idx;
        self.current_mut().insert(idx, node);
        self.cursor.path.push((idx, slot));
        self.cursor.idx = 0;
    }

    /// `/`: the operand left of the cursor becomes the numerator.
    fn insert_fraction(&mut self) {
        let idx = self.cursor.idx;
        let row = self.current_mut();
        let start = operand_start(row, idx);
        let mut num: Row = row.drain(start..idx).collect();
        // "(a+b)/" → numerator a+b: the fraction bar already groups it.
        if num.len() >= 2
            && num[0] == Node::Char('(')
            && matching_close(&num, 0) == Some(num.len() - 1)
        {
            num.pop();
            num.remove(0);
        }
        let slot = if num.is_empty() { 0 } else { 1 };
        self.cursor.idx = start;
        self.insert_structure(Node::Frac(num, Vec::new()), slot);
    }

    // ── Deleting ─────────────────────────────────────────────────────

    pub fn backspace(&mut self) {
        if self.delete_selection().is_some() {
            return;
        }
        self.anchor = None;
        let idx = self.cursor.idx;
        if std::mem::take(&mut self.auto_assign) && self.cursor.path.is_empty() && idx >= 2 {
            // Backspace right after an automatic ":=" removes all of it
            self.row.drain(idx - 2..idx);
            self.cursor.idx -= 2;
            self.auto_at = None;
            return;
        }
        if idx > 0 {
            match &self.current()[idx - 1] {
                Node::Char(_) => {
                    self.current_mut().remove(idx - 1);
                    self.cursor.idx -= 1;
                }
                n if n.is_empty_structure() => {
                    self.current_mut().remove(idx - 1);
                    self.cursor.idx -= 1;
                }
                _ => self.left(), // step into the structure first
            }
        } else if let Some(&(ni, s)) = self.cursor.path.last() {
            let parent = &self.cursor.path[..self.cursor.path.len() - 1].to_vec();
            let node_empty = row_at(&self.row, parent)[ni].is_empty_structure();
            if node_empty {
                row_at_mut(&mut self.row, parent).remove(ni);
                self.cursor.path.pop();
                self.cursor.idx = ni;
            } else if s > 0 {
                self.left();
            } else {
                self.cursor.path.pop();
                self.cursor.idx = ni;
            }
        }
    }

    pub fn delete(&mut self) {
        if self.delete_selection().is_some() {
            return;
        }
        self.anchor = None;
        let idx = self.cursor.idx;
        let Some(n) = self.current().get(idx) else {
            return;
        };
        match n {
            Node::Char(_) => {
                self.current_mut().remove(idx);
            }
            n if n.is_empty_structure() => {
                self.current_mut().remove(idx);
            }
            _ => self.right(),
        }
    }

    // ── Moving ───────────────────────────────────────────────────────

    pub fn right(&mut self) {
        let idx = self.cursor.idx;
        let row = self.current();
        if idx < row.len() {
            if row[idx].slot_count() > 0 {
                self.cursor.path.push((idx, 0));
                self.cursor.idx = 0;
            } else {
                self.cursor.idx += 1;
            }
        } else if let Some(&(ni, s)) = self.cursor.path.last() {
            let parent = row_at(&self.row, &self.cursor.path[..self.cursor.path.len() - 1]);
            if s + 1 < parent[ni].slot_count() {
                *self.cursor.path.last_mut().unwrap() = (ni, s + 1);
                self.cursor.idx = 0;
            } else {
                self.cursor.path.pop();
                self.cursor.idx = ni + 1;
            }
        }
    }

    pub fn left(&mut self) {
        let idx = self.cursor.idx;
        if idx > 0 {
            let n = &self.current()[idx - 1];
            if n.slot_count() > 0 {
                let last = n.slot_count() - 1;
                let len = n.slot(last).len();
                self.cursor.path.push((idx - 1, last));
                self.cursor.idx = len;
            } else {
                self.cursor.idx -= 1;
            }
        } else if let Some(&(ni, s)) = self.cursor.path.last() {
            if s > 0 {
                let parent = row_at(&self.row, &self.cursor.path[..self.cursor.path.len() - 1]);
                let len = parent[ni].slot(s - 1).len();
                *self.cursor.path.last_mut().unwrap() = (ni, s - 1);
                self.cursor.idx = len;
            } else {
                self.cursor.path.pop();
                self.cursor.idx = ni;
            }
        }
    }

    /// Space / Tab: jump out of the current slot to just after its structure.
    /// In a Σ or Π to its next place: index, from, to, term.
    pub fn exit_right(&mut self) {
        if let Some(s) = self.big_slot().filter(|s| *s < TERM) {
            if let Some(at) = self.cursor.path.last_mut() {
                at.1 = s + 1;
            }
            self.end();
            return;
        }
        if let Some((ni, _)) = self.cursor.path.pop() {
            self.cursor.idx = ni + 1;
        }
    }

    /// Move between numerator and denominator of the innermost fraction, or
    /// between rows of the innermost matrix, or the bounds of a Σ or Π.
    pub fn vertical(&mut self, down: bool) {
        let (from, to) = if down { (0, 1) } else { (1, 0) };
        for depth in (0..self.cursor.path.len()).rev() {
            let (ni, s) = self.cursor.path[depth];
            let node = &row_at(&self.row, &self.cursor.path[..depth])[ni];
            if let Node::Matrix { rows, cols, .. } = node {
                let r = s / cols;
                let target = if down {
                    (r + 1 < *rows).then(|| s + cols)
                } else {
                    r.checked_sub(1).map(|_| s - cols)
                };
                if let Some(t) = target {
                    let len = node.slot(t).len();
                    self.cursor.path.truncate(depth);
                    self.cursor.path.push((ni, t));
                    self.cursor.idx = self.cursor.idx.min(len);
                }
                return;
            }
            if matches!(node, Node::Big(..)) {
                let to = if down { FROM } else { TO };
                if s != to && !(down && s == 0) {
                    self.cursor.path.truncate(depth);
                    self.cursor.path.push((ni, to));
                    self.cursor.idx = node_len(&self.row, &self.cursor.path);
                }
                return;
            }
            if matches!(node, Node::Frac(..)) && s == from {
                let len = node.slot(to).len();
                self.cursor.path.truncate(depth);
                self.cursor.path.push((ni, to));
                self.cursor.idx = self.cursor.idx.min(len);
                return;
            }
        }
    }

    pub fn home(&mut self) {
        self.cursor.idx = 0;
    }

    pub fn end(&mut self) {
        self.cursor.idx = self.current().len();
    }
}

// ── Tree → text ──────────────────────────────────────────────────────

/// Plain-text form for the engine, with minimal parentheses.
pub fn to_text(row: &Row) -> String {
    let raw = row_text(row);
    // Cosmetic spacing at top level: "x := 5", "x^2 =".
    let mut s = raw.replacen(":=", " := ", 1);
    if s.ends_with('→') {
        s.insert(s.len() - '→'.len_utf8(), ' ');
    }
    if s.ends_with('=') && !s.ends_with("==") {
        let prev = s[..s.len() - 1].chars().last();
        if !matches!(prev, Some(':' | '<' | '>' | '!' | '=')) {
            s.insert(s.len() - 1, ' ');
        }
    }
    s.trim().to_string()
}

fn node_len(root: &Row, path: &[(usize, usize)]) -> usize {
    row_at(root, path).len()
}

/// Would this term of a Σ or Π read on after it (`a + b`)? It is shown in brackets.
pub fn is_open_term(row: &[Node]) -> bool {
    let mut depth = 0;
    row.iter().any(|n| {
        match n {
            Node::Char('(') => depth += 1,
            Node::Char(')') => depth -= 1,
            _ => {}
        }
        depth == 0
            && matches!(
                n,
                Node::Char('+' | '-' | '−' | '<' | '>' | '≤' | '≥' | '≠' | '=')
            )
    })
}

fn is_atomic(row: &Row) -> bool {
    match row.as_slice() {
        [] => false,
        [n] if n.slot_count() > 0 => !matches!(n, Node::Frac(..) | Node::Sup(_)),
        nodes => {
            let name_char = |n: &Node| matches!(n, Node::Char(c) if is_operand_char(*c));
            if nodes.iter().all(name_char) {
                return true;
            }
            // f(x, y) or (a + b): a group closed by the final ')'
            match matching_open(&nodes.to_vec(), nodes.len() - 1) {
                Some(k) if nodes.last() == Some(&Node::Char(')')) => {
                    nodes[..k].iter().all(name_char)
                }
                _ => false,
            }
        }
    }
}

fn group(row: &Row) -> String {
    let t = row_text(row);
    if is_atomic(row) { t } else { format!("({t})") }
}

fn row_text(row: &Row) -> String {
    let mut out = String::new();
    for (i, n) in row.iter().enumerate() {
        match n {
            Node::Char(c) => out.push(*c),
            Node::Frac(num, den) => {
                let frac = format!("{}/{}", group(num), group(den));
                let prev = out.trim_end().chars().last();
                let next = row.get(i + 1);
                let wrap = matches!(prev, Some('/' | '^'))
                    || matches!(next, Some(Node::Sup(_)) | Some(Node::Char('!')));
                if wrap {
                    out += &format!("({frac})");
                } else {
                    out += &frac;
                }
            }
            Node::Sup(e) => out += &format!("^{}", group(e)),
            Node::Sqrt(x) => out += &format!("sqrt({})", row_text(x)),
            Node::Root(idx, x) => out += &format!("root({}, {})", row_text(x), row_text(idx)),
            Node::Abs(x) => out += &format!("abs({})", row_text(x)),
            Node::Index(x) => out += &format!("[{}]", row_text(x)),
            Node::Big(sign, [index, from, to, term]) => {
                let name = if *sign == '∑' { "sum" } else { "product" };
                let [f, k, a, b] = [term, index, from, to].map(row_text);
                out += &format!("{name}({f}, {k}, {a}, {b})");
            }
            Node::Matrix { rows, cols, cells } => {
                out.push('[');
                for r in 0..*rows {
                    if r > 0 {
                        out += "; ";
                    }
                    for c in 0..*cols {
                        if c > 0 {
                            out += ", ";
                        }
                        out += &row_text(&cells[r * cols + c]);
                    }
                }
                out.push(']');
            }
        }
    }
    out
}

// ── Text → tree ──────────────────────────────────────────────────────

/// Build an editable tree from source text. Text that does not parse becomes
/// plain characters, so nothing the user typed is ever lost.
pub fn from_text(source: &str) -> Row {
    // `M := F*L/4 = kN*m`: the definition, then "=" and the display unit
    if let Some((def, unit, _)) = engine::split_define_show(source)
        && engine::parses(source)
    {
        let mut row = from_text(def);
        row.push(Node::Char('='));
        if let Ok(Some(Stmt::Eval { expr, .. })) = parse_statement(unit) {
            push_expr(&mut row, &expr);
        }
        return row;
    }
    let mut row = Vec::new();
    match parse_statement(source) {
        Ok(Some(stmt)) => match stmt {
            Stmt::Assign { name, expr } => {
                push_str(&mut row, &name);
                push_str(&mut row, ":=");
                push_expr(&mut row, &expr);
            }
            Stmt::FnDef { name, params, body } => {
                push_str(&mut row, &name);
                row.push(Node::Char('('));
                push_str(&mut row, &params.join(","));
                row.push(Node::Char(')'));
                push_str(&mut row, ":=");
                push_expr(&mut row, &body);
            }
            Stmt::Eval {
                expr,
                explicit,
                unit,
            } => {
                push_expr(&mut row, &expr);
                if explicit {
                    row.push(Node::Char('='));
                }
                if let Some(u) = unit {
                    push_expr(&mut row, &u);
                }
            }
            Stmt::Symbolic { expr } => {
                push_expr(&mut row, &expr);
                row.push(Node::Char('→'));
            }
            Stmt::Given => push_str(&mut row, "given"),
            Stmt::Include { file, .. } => push_str(&mut row, &format!("include \"{file}\"")),
            Stmt::UnitDef { name, expr } => {
                push_str(&mut row, "unit");
                row.push(Node::Char(' '));
                push_str(&mut row, &name);
                push_str(&mut row, ":=");
                push_expr(&mut row, &expr);
            }
        },
        Ok(None) => {}
        Err(_) => push_str(&mut row, &source.replace(' ', "")),
    }
    row
}

fn push_str(row: &mut Row, s: &str) {
    row.extend(s.chars().map(Node::Char));
}

fn prec(e: &Expr) -> u8 {
    match &e.kind {
        ExprKind::Num(_)
        | ExprKind::Text(_)
        | ExprKind::Imag(_)
        | ExprKind::Var(_)
        | ExprKind::Call { .. }
        | ExprKind::Matrix { .. }
        | ExprKind::Index { .. } => 100,
        ExprKind::Assign { .. } => 0,
        ExprKind::Binary { op: BinOp::Div, .. } => 100,
        ExprKind::Unary { op: UnOp::Neg, .. } => 7,
        ExprKind::Unary {
            op: UnOp::Factorial,
            ..
        } => 11,
        ExprKind::Unary {
            op: UnOp::Unit,
            expr,
        } => prec(expr),
        ExprKind::Binary { op, .. } => op.precedence(),
    }
}

fn push_wrapped(row: &mut Row, e: &Expr, parens: bool) {
    if parens {
        row.push(Node::Char('('));
        push_expr(row, e);
        row.push(Node::Char(')'));
    } else {
        push_expr(row, e);
    }
}

fn expr_row(e: &Expr) -> Row {
    let mut r = Vec::new();
    push_expr(&mut r, e);
    r
}

fn push_expr(row: &mut Row, e: &Expr) {
    if let Some((sign, [term, index, from, to])) = e.big_operator() {
        row.push(Node::Big(sign, [index, from, to, term].map(expr_row)));
        return;
    }
    match &e.kind {
        ExprKind::Num(v) => push_str(row, &format!("{v}")),
        ExprKind::Imag(v) => push_str(row, &format!("{v}i")),
        ExprKind::Text(t) => push_str(row, &format!("\"{t}\"")),
        ExprKind::Var(name) => push_str(row, name),
        ExprKind::Matrix { rows, cols, items } => {
            row.push(Node::Matrix {
                rows: *rows,
                cols: *cols,
                cells: items.iter().map(expr_row).collect(),
            });
        }
        ExprKind::Index { target, indices } => {
            push_wrapped(
                row,
                target,
                prec(target) < 100 || matches!(target.kind, ExprKind::Binary { .. }),
            );
            let mut idx = Vec::new();
            for (k, a) in indices.iter().enumerate() {
                if k > 0 {
                    idx.push(Node::Char(','));
                }
                push_expr(&mut idx, a);
            }
            row.push(Node::Index(idx));
        }
        ExprKind::Assign { target, value } => {
            push_expr(row, target);
            push_str(row, ":=");
            push_expr(row, value);
        }
        ExprKind::Unary {
            op: UnOp::Neg,
            expr,
        } => {
            row.push(Node::Char('-'));
            push_wrapped(row, expr, prec(expr) < 7);
        }
        ExprKind::Unary {
            op: UnOp::Factorial,
            expr,
        } => {
            push_wrapped(
                row,
                expr,
                prec(expr) < 100 || matches!(expr.kind, ExprKind::Binary { op: BinOp::Div, .. }),
            );
            row.push(Node::Char('!'));
        }
        ExprKind::Unary {
            op: UnOp::Unit,
            expr,
        } => push_expr(row, expr),
        // "5 m": a number and its unit, typed without '*'
        ExprKind::Binary {
            op: BinOp::Mul,
            lhs,
            rhs,
        } if matches!(lhs.kind, ExprKind::Num(_) | ExprKind::Matrix { .. })
            && matches!(rhs.kind, ExprKind::Unary { op: UnOp::Unit, .. }) =>
        {
            push_expr(row, lhs);
            push_expr(row, rhs);
        }
        ExprKind::Binary {
            op: BinOp::Div,
            lhs,
            rhs,
        } => row.push(Node::Frac(expr_row(lhs), expr_row(rhs))),
        ExprKind::Binary {
            op: BinOp::Pow,
            lhs,
            rhs,
        } => {
            let paren =
                prec(lhs) <= 9 || matches!(lhs.kind, ExprKind::Binary { op: BinOp::Div, .. });
            push_wrapped(row, lhs, paren);
            row.push(Node::Sup(expr_row(rhs)));
        }
        ExprKind::Binary { op, lhs, rhs } => {
            // a chain, `a < b < c`: the middle is written once
            let (lhs, op, rhs, chained) = match e.chain_link() {
                Some((first, op, last)) => (first, op, last, true),
                None => (&**lhs, *op, &**rhs, false),
            };
            push_wrapped(row, lhs, !chained && op.wraps_left(prec(lhs)));
            push_str(row, op.symbol().trim());
            push_wrapped(row, rhs, prec(rhs) <= op.precedence());
        }
        ExprKind::Call { name, args } => match (name.as_str(), args.as_slice()) {
            ("sqrt", [x]) => row.push(Node::Sqrt(expr_row(x))),
            ("root", [x, n]) => row.push(Node::Root(expr_row(n), expr_row(x))),
            ("abs", [x]) => row.push(Node::Abs(expr_row(x))),
            _ => {
                push_str(row, name);
                row.push(Node::Char('('));
                for (i, a) in args.iter().enumerate() {
                    if i > 0 {
                        row.push(Node::Char(','));
                    }
                    push_expr(row, a);
                }
                row.push(Node::Char(')'));
            }
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine::{ResultKind, Worksheet};

    fn typed(keys: &str) -> Editor {
        let mut e = Editor::new(0, "");
        e.type_str(keys);
        e
    }

    /// Value shown for the last statement of a script.
    fn value(script: &str) -> Option<String> {
        let res = Worksheet::from_script(script).recalculate();
        let last = res.last()?;
        assert_ne!(last.kind, ResultKind::Error, "{script}: {:?}", last.error);
        last.display.clone()
    }

    #[test]
    fn typing_builds_structures() {
        let cases = [
            ("1/2", "1/2"),
            ("a+b/c", "a + b/c"),
            ("(a+b)/2", "(a + b)/2"),
            ("x^2 +1", "x^2 + 1"),
            ("2^3^2", "2^(3^2)"),
            ("\\16 +1", "sqrt(16) + 1"),
            ("sqrt(9) *2", "sqrt(9)*2"),
            ("|-3 +1", "abs(-3) + 1"),
            ("sin(x)/2", "sin(x)/2"),
            ("x^2/3", "x^(2/3)"),
            ("x^2 /3", "(x^2)/3"),
            ("M:=F*L/4", "M := F*L/4"),
            ("f(3)=", "f(3) ="),
        ];
        for (keys, want) in cases {
            let got = typed(keys).source().replace(" + ", "+").replace("+", " + ");
            assert_eq!(got, want, "keys: {keys}");
        }
    }

    #[test]
    fn typed_formulas_evaluate_correctly() {
        let mut e = typed("1/2 +1/4");
        assert_eq!(value(&format!("{} =", e.source())).as_deref(), Some("0.75"));
        e = typed("(1+3)/(2)"); // parens around the denominator are kept as characters
        assert_eq!(value(&format!("{} =", e.source())).as_deref(), Some("2"));
        e = typed("2^3 /4");
        assert_eq!(value(&format!("{} =", e.source())).as_deref(), Some("2"));
        e = typed("1/2^2"); // exponent inside the denominator
        assert_eq!(value(&format!("{} =", e.source())).as_deref(), Some("0.25"));
    }

    #[test]
    fn navigation_through_fraction() {
        let mut e = typed("a/b");
        assert_eq!(
            e.cursor,
            Cursor {
                path: vec![(0, 1)],
                idx: 1
            }
        );
        e.vertical(false);
        assert_eq!(e.cursor.path, vec![(0, 0)]);
        e.right(); // end of numerator → start of denominator
        assert_eq!(
            e.cursor,
            Cursor {
                path: vec![(0, 1)],
                idx: 0
            }
        );
        e.end();
        e.right(); // leave fraction
        assert_eq!(
            e.cursor,
            Cursor {
                path: vec![],
                idx: 1
            }
        );
        e.left(); // enter denominator from the right
        assert_eq!(
            e.cursor,
            Cursor {
                path: vec![(0, 1)],
                idx: 1
            }
        );
        e.home();
        e.left();
        e.left(); // numerator → before fraction
        e.left();
        assert_eq!(
            e.cursor,
            Cursor {
                path: vec![],
                idx: 0
            }
        );
    }

    #[test]
    fn backspace_behaviour() {
        let mut e = typed("x^");
        e.backspace(); // empty exponent is removed
        assert_eq!(e.source(), "x");
        let mut e = typed("1/");
        e.backspace(); // at start of empty denominator → step into numerator
        e.backspace(); // delete the 1
        e.backspace(); // fraction now empty → removed
        assert_eq!(e.source(), "");
        assert_eq!(e.cursor, Cursor::default());
    }

    #[test]
    fn space_leaves_slot() {
        let e = typed("x^2 -1");
        assert_eq!(e.source(), "x^2-1");
        let e = typed("x^2-1");
        assert_eq!(e.source(), "x^(2-1)");
    }

    #[test]
    fn roundtrip_keeps_values() {
        let sources = [
            "M := F*L/4",
            "h(a, b) := (a + b)/(a - b)^2",
            "c := sqrt(3^2 + 4^2)",
            "root(27, 3) + abs(-2) =",
            "fact(n) := if(n <= 1, 1, n*fact(n - 1))",
            "fact(10)/1e6 =",
            "2^3^2 =",
            "-2^2 =",
            "(1/2)^2 =",
            "a/b/c",
            "1/(2/4) =",
            "5!/3! =",
            "x == 3",
            "F := 12 kN",
            "M = kN*m",
            "10 kN/2 m =",
            "A := 3 m^2 + 20 cm*1 m",
            "sin(30°) =",
            "A := [1, 2; 3, 4]",
            "A[2, 1] + v[3] =",
            "[1; 2] m =",
            "z := 3 + 4i",
            "s(n) := line(t := 0, for(k, 1..n, t := t + k), t)",
            "A^T*A^-1 =",
            "diff(x^3, x) →",
            "solve(x^2 - 1 == 0, x) →",
        ];
        for src in sources {
            let back = to_text(&from_text(src));
            let a = engine::parse_statement(src).unwrap().unwrap();
            let b = engine::parse_statement(&back)
                .unwrap_or_else(|e| panic!("{src} → {back}: {e}"))
                .unwrap();
            assert_eq!(stmt_key(&a), stmt_key(&b), "{src} → {back}");
        }
    }

    /// Statement shape without spans.
    fn stmt_key(s: &Stmt) -> String {
        match s {
            Stmt::Assign { name, expr } => format!("{name}:={expr}"),
            Stmt::FnDef { name, params, body } => format!("{name}({}):={body}", params.join(",")),
            Stmt::Eval { expr, unit, .. } => format!(
                "{expr}={}",
                unit.as_ref().map(|u| u.to_string()).unwrap_or_default()
            )
            .replace(char::is_whitespace, ""),
            Stmt::Symbolic { expr } => format!("{expr}→"),
            Stmt::UnitDef { name, expr } => format!("unit {name}:={expr}"),
            Stmt::Given => "given".into(),
            Stmt::Include { file, .. } => format!("include {file}"),
        }
    }

    #[test]
    fn typing_matrices() {
        let e = typed("[1,2;3,4");
        assert_eq!(e.source(), "[1, 2; 3, 4]");
        let e = typed("A:=[1,2;3,4] ");
        assert_eq!(e.source(), "A := [1, 2; 3, 4]");
        let e = typed("A[2,1] +1");
        assert_eq!(e.source(), "A[2,1]+1");
        let e = typed("[max(1,2),3");
        assert_eq!(e.source(), "[max(1,2), 3]"); // the comma inside max() stays a comma
        let mut e = typed("[1,2;3,4");
        e.vertical(false);
        assert_eq!(e.cursor.path, vec![(0, 1)]); // up from the "4" cell to the "2" cell
        assert!(e.matrix_add(true));
        assert_eq!(e.source(), "[1, 2; , ; 3, 4]");
        assert!(e.matrix_remove(false));
        assert_eq!(e.source(), "[1; ; 3]");
        assert_eq!(value("[1,2;3,4]*[1;1] =").as_deref(), Some("[3; 7]"));
    }

    #[test]
    fn invalid_text_is_kept() {
        let e = Editor::new(0, "2 + * 3");
        assert_eq!(e.source(), "2+*3");
    }

    fn sel_text(e: &Editor) -> String {
        e.selected_text().unwrap_or_default().replace(' ', "")
    }

    #[test]
    fn selection_takes_whole_structures() {
        // a+b/c|  then Shift+Left x2: from outside into the fraction → whole fraction
        let mut e = Editor::new(0, "");
        e.type_str("a+b/c");
        e.exit_right();
        e.begin_select();
        e.left();
        e.left();
        assert_eq!(
            sel_text(&e),
            "b/c",
            "leaving into a fraction selects all of it"
        );
        for _ in 0..4 {
            e.left();
        }
        assert_eq!(sel_text(&e), "+b/c");
        // inside one slot: only that part
        let mut e = Editor::new(0, "x/(a+bc)");
        e.home();
        e.right();
        e.vertical(true); // denominator, start
        e.begin_select();
        e.right();
        e.right();
        assert_eq!(sel_text(&e), "a+");
        // grow: the structure, then everything
        e.select_grow();
        assert_eq!(sel_text(&e), "x/(a+bc)");
        e.type_str("q");
        assert_eq!(e.source(), "q");
    }

    #[test]
    fn selection_never_splits_roots_and_matrices() {
        // Shift+Left from after a root: the whole root, never part of it
        let mut e = Editor::new(0, "1+sqrt(x+2)");
        e.end();
        e.begin_select();
        e.left();
        assert_eq!(sel_text(&e), "sqrt(x+2)");
        // a matrix the same way
        let mut e = Editor::new(0, "2*[1, 2; 3, 4]");
        e.end();
        e.begin_select();
        e.left();
        let m = sel_text(&e);
        assert!(m.starts_with('[') && m.ends_with(']'), "{m}");
        // anchored inside a root, the caret outside: the root is taken whole
        let mut e = Editor::new(0, "sqrt(ab)+c");
        e.home();
        e.right(); // into the root, before a
        e.right(); // after a
        e.begin_select();
        let inside = e.cursor.clone();
        e.set_cursor(Cursor {
            path: vec![],
            idx: e.row.len(),
        });
        e.anchor = Some(inside);
        assert_eq!(sel_text(&e), "sqrt(ab)+c");
    }

    #[test]
    fn select_grow_steps_out_one_structure_at_a_time() {
        // caret inside the numerator of a fraction inside a root
        let mut e = Editor::new(0, "y+sqrt(a/b)");
        e.home();
        e.right();
        e.right();
        e.right(); // into the root
        e.right(); // into the numerator
        assert!(!e.cursor.path.is_empty());
        e.select_grow();
        assert_eq!(sel_text(&e), "a/b");
        e.select_grow();
        assert_eq!(sel_text(&e), "sqrt(a/b)");
        e.select_grow();
        assert_eq!(sel_text(&e), "y+sqrt(a/b)");
        // nothing bigger than everything
        e.select_grow();
        assert_eq!(sel_text(&e), "y+sqrt(a/b)");
    }

    #[test]
    fn cut_and_paste_keeps_the_formula_whole() {
        // cut the fraction, paste it at the end: same structures, new order
        let mut e = Editor::new(0, "x/2+y");
        e.home();
        e.begin_select();
        e.right(); // the whole fraction
        let piece = e.selected_text().unwrap();
        assert_eq!(piece.replace(' ', ""), "x/2");
        e.delete_selection();
        assert_eq!(e.source().replace(' ', ""), "+y");
        e.end();
        e.paste_text(&piece);
        assert_eq!(e.source().replace(' ', ""), "+yx/2");
        assert!(matches!(e.row.last(), Some(Node::Frac(..))));
        // Ctrl+A then typing replaces everything
        e.select_all();
        e.type_str("1");
        assert_eq!(e.source(), "1");
        // pasting engine text with units and a subscript keeps what it means
        let mut f = Editor::new(1, "");
        f.paste_text("F_d := 12 kN");
        let script = format!("{}\nF_d = N", f.source());
        assert_eq!(value(&script).as_deref(), Some("12000"), "{script}");
    }

    #[test]
    fn subscript_names_and_words() {
        let mut e = Editor::new(0, "2*b_top");
        // select "top" only
        e.anchor = Some(Cursor {
            path: vec![],
            idx: 4,
        });
        assert_eq!(sel_text(&e), "top");
        // from inside "b" across the "_": the whole name
        e.anchor = Some(Cursor {
            path: vec![],
            idx: 3,
        });
        e.cursor.idx = 5;
        assert_eq!(sel_text(&e), "b_top");
        e.set_cursor(Cursor {
            path: vec![],
            idx: 1,
        });
        e.select_word();
        assert_eq!(sel_text(&e), "2");
        e.select_all();
        assert_eq!(sel_text(&e), "2*b_top");
        // an exponent alone takes its base
        let mut e = Editor::new(0, "2*h^3");
        e.begin_select();
        e.left();
        assert_eq!(sel_text(&e), "h^3");
    }

    #[test]
    fn typing_over_and_wrapping() {
        let mut e = Editor::new(0, "a+b");
        e.select_all();
        e.type_char('/');
        e.type_str("2");
        assert_eq!(e.source(), "(a+b)/2");
        let mut e = Editor::new(0, "a+b");
        e.select_all();
        e.type_char('^');
        e.type_str("2");
        assert_eq!(e.source(), "(a+b)^2");
        let mut e = Editor::new(0, "x+1");
        e.select_all();
        e.type_char('√');
        assert_eq!(e.source(), "sqrt(x+1)");
        let mut e = Editor::new(0, "x+1");
        e.select_all();
        e.type_char('(');
        assert_eq!(e.source(), "(x+1)");
        // delete, collapse
        let mut e = Editor::new(0, "abc");
        e.home();
        e.begin_select();
        e.right();
        e.backspace();
        assert_eq!(e.source(), "bc");
        assert!(e.selection().is_none());
    }

    #[test]
    fn copy_and_paste_pieces() {
        let mut e = Editor::new(0, "F*L/4");
        e.select_all();
        let piece = e.selected_text().unwrap();
        let mut f = Editor::new(1, "M:=2*");
        f.paste_text(&piece);
        assert_eq!(f.source().replace(' ', ""), "M:=2*(F*L)/4");
        assert!(
            matches!(f.row.last(), Some(Node::Frac(..))),
            "the fraction stays a fraction"
        );
        // a selection is replaced by the paste
        let mut g = Editor::new(2, "x+y");
        g.anchor = Some(Cursor {
            path: vec![],
            idx: 2,
        });
        g.paste_text("z^2");
        assert_eq!(g.source(), "x+z^2");
    }

    #[test]
    fn name_at_caret_and_completion() {
        let mut e = Editor::new(0, "");
        e.type_str("A*B_to");
        assert_eq!(e.word_at_caret(), Some(("B_to".to_string(), false)));
        e.complete_word("B_top");
        assert_eq!(e.source().replace(' ', ""), "A*B_top");
        let mut e = Editor::new(0, "");
        e.type_str("12 k");
        assert_eq!(
            e.word_at_caret(),
            Some(("k".to_string(), true)),
            "after a number: a unit"
        );
        e.type_str("+3");
        assert_eq!(e.word_at_caret(), None);
    }

    #[test]
    fn equals_defines_new_names() {
        let ctx = |script: &str| {
            let ws = Worksheet::from_script(script);
            std::rc::Rc::new(ws.env_before(u64::MAX))
        };
        let with = |script: &str, keys: &str| {
            let mut e = Editor::new(0, "");
            e.context = Some(ctx(script));
            e.type_str(keys);
            e
        };
        // new names: "=" becomes ":="
        let e = with("", "x=5");
        assert_eq!(e.source().replace(' ', ""), "x:=5");
        assert_eq!(with("", "f(t)=t^2").source().replace(' ', ""), "f(t):=t^2");
        // a known name, a call with values, or an expression: "=" shows a value
        assert_eq!(with("x := 2", "x=").source().replace(' ', ""), "x=");
        assert_eq!(
            with("f(t) := t", "f(3)=").source().replace(' ', ""),
            "f(3)="
        );
        assert_eq!(with("", "2+3=").source().replace(' ', ""), "2+3=");
        // a unit name starting a region is a new variable (A the area, not the ampere)
        assert_eq!(with("", "A=5").source().replace(' ', ""), "A:=5");
        assert_eq!(with("A := 1 m^2", "A=").source().replace(' ', ""), "A=");
        // "=" twice: a plain "="
        let e = with("", "y==");
        assert_eq!(e.source().replace(' ', ""), "y=");
        assert!(!e.assign_note());
        // the note stays while the automatic ":=" is there
        let mut e = with("", "z=");
        assert!(e.assign_note() && e.auto_assign);
        e.type_str("4");
        assert!(e.assign_note() && !e.auto_assign);
        assert_eq!(e.source().replace(' ', ""), "z:=4");
        // Backspace right after it removes the whole ":="
        let mut e = with("", "w=");
        e.backspace();
        assert_eq!(e.source().replace(' ', ""), "w");
    }

    #[test]
    fn plain_words_become_text() {
        let mut e = Editor::new(0, "");
        e.context = Some(std::rc::Rc::new(
            Worksheet::from_script("x := 1").env_before(u64::MAX),
        ));
        e.type_str("Beam");
        assert_eq!(e.plain_word().as_deref(), Some("Beam"));
        let check = |keys: &str| {
            let mut e2 = Editor::new(0, "");
            e2.context = e.context.clone();
            e2.type_str(keys);
            e2.plain_word()
        };
        assert_eq!(check("x"), None, "a defined name stays math");
        assert_eq!(check("sin"), None, "a function stays math");
        assert_eq!(check("kN"), None, "a unit stays math");
        assert_eq!(check("a2"), None, "not just letters");
        assert_eq!(check("F:=2"), None);
    }

    #[test]
    fn include_and_file_names() {
        let e = typed("include \"sub/mat_c40 - v2.vnomen\"");
        assert_eq!(e.source(), "include \"sub/mat_c40 - v2.vnomen\"");
        assert_eq!(from_text(&e.source()), e.row);
        assert_eq!(
            typed("include ").include_sentence("t").as_deref(),
            Some("include ")
        );
        assert_eq!(typed("include ").include_sentence("\""), None);
        assert_eq!(typed("include").plain_word(), None);
        assert_eq!(
            typed("A:=READCSV(\"a/b=c.csv\")").source(),
            "A := READCSV(\"a/b=c.csv\")"
        );
    }

    #[test]
    fn greek_commands() {
        assert_eq!(typed("\\delta").source(), "δ");
        assert_eq!(typed("\\Phi_0").source(), "Φ_0");
        assert_eq!(typed("2*\\pi*r").source(), "2*π*r");
        assert_eq!(typed("\\varphi").source(), "ϕ");
        assert_eq!(typed("\\epsilon").source(), "ε");
        // not a command: a square root, as `\` alone always was
        assert_eq!(typed("\\16 +1").source(), "sqrt(16)+1");
        assert_eq!(typed("\\sqrt9").source(), "sqrt(9)");
        assert_eq!(typed("\\x+1").source(), "sqrt(x+1)");
        // "\p" may still become \pi / \phi / \psi: wait
        let e = typed("\\p");
        assert_eq!(e.row, vec![Node::Char('\\'), Node::Char('p')]);
        // a Greek name evaluates
        assert_eq!(value("δ := 0.5\n2*δ ="), Some("1".into()));
        assert_eq!(value("2*π ="), value("2*pi ="));
    }

    #[test]
    fn typing_sums_and_products() {
        // index, bounds and term where they stand; "=" and Space go on
        let e = typed("\\sumk=1 n k^2");
        assert_eq!(e.source(), "sum(k^2, k, 1, n)");
        assert_eq!(
            value(&format!("n := 4\n{} =", e.source())),
            Some("30".into())
        );
        assert_eq!(typed("∏j=1 5 j").source(), "product(j, j, 1, 5)");
        assert_eq!(value("product(j, j, 1, 5) ="), Some("120".into()));
        // after the term, Space leaves it
        assert_eq!(typed("\\sumk=1 3 k +1").source(), "sum(k, k, 1, 3)+1");
        assert_eq!(typed("\\sumk=1 3 k /2").source(), "sum(k, k, 1, 3)/2");
        assert_eq!(typed("2*\\sumk=1 3 k").source(), "2*sum(k, k, 1, 3)");
        // one in the other
        let e = typed("\\sumk=1 3 \\sumj=1 k j*k");
        assert_eq!(e.source(), "sum(sum(j*k, j, 1, k), k, 1, 3)");
        assert_eq!(value(&format!("{} =", e.source())), Some("25".into()));
        // a Greek name is still one: \sigma, \psi, \pi
        assert_eq!(typed("\\sigma").source(), "σ");
        assert_eq!(typed("\\pi").source(), "π");
    }

    #[test]
    fn sums_open_as_they_were_typed() {
        for s in [
            "sum(k^2, k, 1, n)",
            "product(1 + x[i], i, 1, 3)",
            "2*sum(k, k, 1, 3)*x",
            "sum(k, k, 1, 3)^2",
            "sum(k, k, 1, 3)/2",
        ] {
            let row = from_text(s);
            assert_eq!(to_text(&row).replace(' ', ""), s.replace(' ', ""));
            assert_eq!(from_text(&to_text(&row)), row, "{s}");
        }
        // of a vector they are functions
        assert_eq!(from_text("sum(v)").len(), 6);
    }

    #[test]
    fn moving_and_deleting_in_a_sum() {
        let mut e = typed("\\sumk=1 n k");
        let slot = |e: &Editor| e.cursor.path.last().map(|p| p.1);
        assert_eq!(slot(&e), Some(TERM));
        e.vertical(false);
        assert_eq!(slot(&e), Some(TO));
        e.vertical(true);
        assert_eq!(slot(&e), Some(FROM));
        e.vertical(false);
        assert_eq!(slot(&e), Some(TO));
        // an empty one goes with one Backspace
        let mut e = typed("a+\\sum");
        e.backspace();
        assert_eq!(e.source(), "a+");
    }

    #[test]
    fn typing_sqrt_name_converts() {
        let e = typed("abs(x");
        assert_eq!(e.row, vec![Node::Abs(vec![Node::Char('x')])]);
    }
}
