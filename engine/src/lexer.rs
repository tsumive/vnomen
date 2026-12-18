//! Text -> tokens. Accepts ASCII operators and their math look-alikes
//! (`·` `×` `÷` `−` `≤` `≥` `≠` `≔`) so pasted formulas just work.

use crate::error::{MathError, Result, Span};

#[derive(Debug, Clone, PartialEq)]
pub enum Tok {
    Num(f64),
    /// `4i`: imaginary number literal
    Imag(f64),
    Ident(String),
    /// `"data.csv"`: text, only for file names
    Str(String),
    Plus,
    Minus,
    Star,
    Slash,
    Caret,
    Bang,
    LParen,
    RParen,
    LBracket,
    RBracket,
    Comma,
    /// `;` separates matrix rows
    Semicolon,
    /// `..` range
    DotDot,
    /// `:=` define
    Assign,
    /// `=` evaluate and display
    Eq,
    /// `==` comparison
    EqEq,
    NotEq,
    Lt,
    Le,
    Gt,
    Ge,
    Question,
    /// `→` or `->`: evaluate symbolically
    Arrow,
    Eof,
}

impl Tok {
    /// Human readable name for error messages.
    pub fn describe(&self) -> String {
        match self {
            Tok::Num(v) => format!("number {v}"),
            Tok::Imag(v) => format!("number {v}i"),
            Tok::Ident(s) => format!("name '{s}'"),
            Tok::Str(s) => format!("text \"{s}\""),
            Tok::Eof => "end of input".to_string(),
            other => format!("'{}'", other.symbol()),
        }
    }

    pub fn symbol(&self) -> &'static str {
        match self {
            Tok::Plus => "+",
            Tok::Minus => "-",
            Tok::Star => "*",
            Tok::Slash => "/",
            Tok::Caret => "^",
            Tok::Bang => "!",
            Tok::LParen => "(",
            Tok::RParen => ")",
            Tok::LBracket => "[",
            Tok::RBracket => "]",
            Tok::Comma => ",",
            Tok::Semicolon => ";",
            Tok::DotDot => "..",
            Tok::Assign => ":=",
            Tok::Eq => "=",
            Tok::EqEq => "==",
            Tok::NotEq => "!=",
            Tok::Lt => "<",
            Tok::Le => "<=",
            Tok::Gt => ">",
            Tok::Ge => ">=",
            Tok::Question => "?",
            Tok::Arrow => "→",
            Tok::Num(_) | Tok::Imag(_) | Tok::Ident(_) | Tok::Str(_) | Tok::Eof => "",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Token {
    pub tok: Tok,
    pub span: Span,
}

pub fn is_ident_start(c: char) -> bool {
    c.is_alphabetic() || c == '_' || c == '°'
}

pub fn is_ident_continue(c: char) -> bool {
    c.is_alphanumeric() || c == '_' || c == '\''
}

/// Split `src` into tokens. The last token is always [`Tok::Eof`].
pub fn tokenize(src: &str) -> Result<Vec<Token>> {
    let chars: Vec<char> = src.chars().collect();
    let n = chars.len();
    let digit_at = |j: usize| j < n && chars[j].is_ascii_digit();
    let mut out = Vec::new();
    let mut i = 0;

    while i < n {
        let c = chars[i];
        if c.is_whitespace() {
            i += 1;
            continue;
        }
        let start = i;

        // Numbers: 12, 1.5, .5, 1e3, 2.5E-4
        if c.is_ascii_digit() || (c == '.' && digit_at(i + 1)) {
            while digit_at(i) {
                i += 1;
            }
            // "1..5" is a range: the '.' is not a decimal point
            if i < n && chars[i] == '.' && chars.get(i + 1) != Some(&'.') {
                i += 1;
                while digit_at(i) {
                    i += 1;
                }
            }
            if i < n && (chars[i] == 'e' || chars[i] == 'E') {
                let mut j = i + 1;
                if j < n && (chars[j] == '+' || chars[j] == '-') {
                    j += 1;
                }
                // Only an exponent if digits follow; otherwise `2e` is `2` then name `e`.
                if digit_at(j) {
                    i = j;
                    while digit_at(i) {
                        i += 1;
                    }
                }
            }
            let text: String = chars[start..i].iter().collect();
            let value: f64 = text.parse().map_err(|_| {
                MathError::new(format!("invalid number '{text}'"), Span::new(start, i))
            })?;
            // "4i": imaginary literal (but not "4in" or "4 i")
            if i < n && chars[i] == 'i' && !chars.get(i + 1).is_some_and(|c| is_ident_continue(*c))
            {
                i += 1;
                out.push(Token {
                    tok: Tok::Imag(value),
                    span: Span::new(start, i),
                });
                continue;
            }
            out.push(Token {
                tok: Tok::Num(value),
                span: Span::new(start, i),
            });
            continue;
        }

        // Names: x, F_max, α, x', π
        if is_ident_start(c) {
            i += 1; // the first character may be one that cannot continue a name ('°')
            while i < n && is_ident_continue(chars[i]) {
                i += 1;
            }
            let name: String = chars[start..i].iter().collect();
            out.push(Token {
                tok: Tok::Ident(name),
                span: Span::new(start, i),
            });
            continue;
        }

        // Text: "data.csv" (a file name for READCSV)
        if c == '"' || c == '“' || c == '”' {
            i += 1;
            while i < n && !matches!(chars[i], '"' | '“' | '”') {
                i += 1;
            }
            if i == n {
                return Err(MathError::new(
                    "the text has no closing \"",
                    Span::new(start, n),
                ));
            }
            let text: String = chars[start + 1..i].iter().collect();
            i += 1;
            out.push(Token {
                tok: Tok::Str(text),
                span: Span::new(start, i),
            });
            continue;
        }

        let next = chars.get(i + 1).copied();
        let (tok, len) = match (c, next) {
            (':', Some('=')) => (Tok::Assign, 2),
            ('-', Some('>')) => (Tok::Arrow, 2),
            ('→', _) => (Tok::Arrow, 1),
            ('.', Some('.')) => (Tok::DotDot, 2),
            (';', _) => (Tok::Semicolon, 1),
            ('=', Some('=')) => (Tok::EqEq, 2),
            ('!', Some('=')) => (Tok::NotEq, 2),
            ('<', Some('=')) => (Tok::Le, 2),
            ('>', Some('=')) => (Tok::Ge, 2),
            ('≔', _) => (Tok::Assign, 1),
            ('+', _) => (Tok::Plus, 1),
            ('-' | '−', _) => (Tok::Minus, 1),
            ('*' | '·' | '×' | '⋅', _) => (Tok::Star, 1),
            ('/' | '÷', _) => (Tok::Slash, 1),
            ('^', _) => (Tok::Caret, 1),
            ('!', _) => (Tok::Bang, 1),
            ('(', _) => (Tok::LParen, 1),
            (')', _) => (Tok::RParen, 1),
            ('[', _) => (Tok::LBracket, 1),
            (']', _) => (Tok::RBracket, 1),
            (',', _) => (Tok::Comma, 1),
            ('=', _) => (Tok::Eq, 1),
            ('<', _) => (Tok::Lt, 1),
            ('>', _) => (Tok::Gt, 1),
            ('≤', _) => (Tok::Le, 1),
            ('≥', _) => (Tok::Ge, 1),
            ('≠', _) => (Tok::NotEq, 1),
            ('?', _) => (Tok::Question, 1),
            _ => {
                return Err(MathError::new(
                    format!("unexpected character '{c}'"),
                    Span::new(start, start + 1),
                ));
            }
        };
        i += len;
        out.push(Token {
            tok,
            span: Span::new(start, i),
        });
    }

    out.push(Token {
        tok: Tok::Eof,
        span: Span::new(n, n),
    });
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn toks(s: &str) -> Vec<Tok> {
        tokenize(s).unwrap().into_iter().map(|t| t.tok).collect()
    }

    #[test]
    fn numbers() {
        assert_eq!(toks("1.5e3"), vec![Tok::Num(1500.0), Tok::Eof]);
        assert_eq!(toks(".5"), vec![Tok::Num(0.5), Tok::Eof]);
        assert_eq!(
            toks("2e"),
            vec![Tok::Num(2.0), Tok::Ident("e".into()), Tok::Eof]
        );
        assert_eq!(toks("2.5E-2"), vec![Tok::Num(0.025), Tok::Eof]);
        assert_eq!(
            toks("1..5"),
            vec![Tok::Num(1.0), Tok::DotDot, Tok::Num(5.0), Tok::Eof]
        );
        assert_eq!(toks("4i"), vec![Tok::Imag(4.0), Tok::Eof]);
        assert_eq!(
            toks("4in"),
            vec![Tok::Num(4.0), Tok::Ident("in".into()), Tok::Eof]
        );
        assert_eq!(
            toks("2.5i+1"),
            vec![Tok::Imag(2.5), Tok::Plus, Tok::Num(1.0), Tok::Eof]
        );
    }

    #[test]
    fn names_and_operators() {
        assert_eq!(
            toks("F_max := α·x'"),
            vec![
                Tok::Ident("F_max".into()),
                Tok::Assign,
                Tok::Ident("α".into()),
                Tok::Star,
                Tok::Ident("x'".into()),
                Tok::Eof
            ]
        );
        assert_eq!(
            toks("a<=b"),
            vec![
                Tok::Ident("a".into()),
                Tok::Le,
                Tok::Ident("b".into()),
                Tok::Eof
            ]
        );
    }

    #[test]
    fn spans_count_characters() {
        let t = tokenize("π + 1").unwrap();
        assert_eq!(t[2].span, Span::new(4, 5));
    }

    #[test]
    fn bad_character() {
        let e = tokenize("2 $ 3").unwrap_err();
        assert_eq!(e.span, Some(Span::new(2, 3)));
    }
}
