//! A part of a filter written with `&&` or brackets: `Level>=60 && (Country=0 || Country=2)`.
//!
//! The filter grammar of [`super::Filter::parse`] stays as it is: commas between parts that must all hold, `||`
//! between conditions of which one must. This adds, inside one part, `&&` (binds before `||`), round brackets and
//! `!(…)`. Every leaf is one condition `column sign value` as that grammar reads it. A part where no leaf is a
//! condition is plain text, as before; one that is partly understood says where it stops being so
//! ([`Problem`]), and is then read as before too, so a saved filter finds the rows it found.
//!
//! Bounded: at most [`DEEPEST`] brackets inside each other and [`MOST_LEAVES`] conditions in one part.

use super::{ColumnView, Condition, Left};

/// Brackets inside brackets.
pub(super) const DEEPEST: usize = 8;
/// Conditions in one part.
pub(super) const MOST_LEAVES: usize = 64;

/// The signs a condition is split at, as [`super::Filter::parse`] tries them.
pub(super) const SIGNS: [&str; 10] = ["!~", "<=", ">=", "!=", "^=", "~", "=", "<", ">", "@"];

pub(super) enum Expr {
    All(Vec<Expr>),
    Any(Vec<Expr>),
    Not(Box<Expr>),
    Is(Condition),
}

impl Expr {
    /// Where the row has no such number no condition holds ([`Condition::holds`]), so `!(…)` of it does.
    pub(super) fn holds(&self, text: &impl Fn(&Left) -> Option<String>) -> bool {
        match self {
            Self::All(all) => all.iter().all(|e| e.holds(text)),
            Self::Any(any) => any.iter().any(|e| e.holds(text)),
            Self::Not(e) => !e.holds(text),
            Self::Is(c) => c.holds(text),
        }
    }
}

/// Where a part is not understood: bytes `from..to` of the part, and why, in words for the person who typed it.
#[derive(Debug, PartialEq)]
pub(super) struct Problem {
    pub from: usize,
    pub to: usize,
    pub message: String,
}

pub(super) enum Parsed {
    Expr(Expr),
    /// No leaf is a condition: the part is plain text.
    Plain,
    Problem(Problem),
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Token {
    Open(usize),
    Close(usize),
    Not(usize),
    And(usize),
    Or(usize),
    /// A leaf's bytes, trimmed.
    Leaf(usize, usize),
}

/// Whether `part` may be an expression: it has `&&` outside double quotes, or opens with a bracket.
pub(super) fn looks_like(part: &str) -> bool {
    if part.starts_with('(') || negates(part, 0) {
        return true;
    }
    let mut quoted = false;
    part.char_indices().any(|(i, ch)| {
        quoted ^= ch == '"';
        !quoted && part[i..].starts_with("&&")
    })
}

/// Whether `!` at `at` stands before a bracket (`!(`, `! (`): a `!` anywhere else is a sign's or a value's.
fn negates(part: &str, at: usize) -> bool {
    part[at..]
        .strip_prefix('!')
        .is_some_and(|rest| rest.trim_start().starts_with('('))
}

/// `part` cut into brackets, signs and leaves. A leaf runs to the next `&&`, `||` or to a `)` it did not open,
/// outside double quotes: `name~"a (b)"` and `name~f(x)` are each one leaf.
fn tokens(part: &str) -> Vec<Token> {
    let mut out = Vec::new();
    let mut at = 0;
    let mut operand = true;
    while at < part.len() {
        let rest = &part[at..];
        let space = rest.len() - rest.trim_start().len();
        if space > 0 {
            at += space;
            continue;
        }
        if operand && rest.starts_with('(') {
            out.push(Token::Open(at));
            at += 1;
        } else if operand && negates(part, at) {
            out.push(Token::Not(at));
            at += 1;
        } else if rest.starts_with(')') && !operand {
            out.push(Token::Close(at));
            at += 1;
        } else if rest.starts_with("&&") && !operand {
            out.push(Token::And(at));
            (at, operand) = (at + 2, true);
        } else if rest.starts_with("||") && !operand {
            out.push(Token::Or(at));
            (at, operand) = (at + 2, true);
        } else {
            let end = at + leaf_len(rest);
            let leaf = part[at..end].trim_end();
            out.push(Token::Leaf(at, at + leaf.len()));
            // A leaf of no length is a sign or a bracket where a condition belongs: it is passed, and said.
            match part[at..].chars().next() {
                Some(first) if end == at => {
                    let sign = if rest.starts_with("&&") || rest.starts_with("||") {
                        2
                    } else {
                        first.len_utf8()
                    };
                    out.push(match first {
                        ')' => Token::Close(at),
                        '&' => Token::And(at),
                        _ => Token::Or(at),
                    });
                    (at, operand) = (at + sign, first != ')');
                }
                _ => (at, operand) = (end, false),
            }
        }
    }
    out
}

/// How many bytes of `rest` are one leaf.
fn leaf_len(rest: &str) -> usize {
    let (mut quoted, mut open) = (false, 0usize);
    for (i, ch) in rest.char_indices() {
        match ch {
            '"' => quoted = !quoted,
            _ if quoted => {}
            '(' => open += 1,
            ')' if open == 0 => return i,
            ')' => open -= 1,
            _ if rest[i..].starts_with("&&") || rest[i..].starts_with("||") => return i,
            _ => {}
        }
    }
    rest.len()
}

struct Parser<'a, C> {
    part: &'a str,
    tokens: Vec<Token>,
    next: usize,
    leaves: usize,
    condition: &'a C,
    columns: &'a [ColumnView],
}

fn problem<T>(from: usize, to: usize, message: impl Into<String>) -> Result<T, Problem> {
    Err(Problem {
        from,
        to,
        message: message.into(),
    })
}

impl<C: Fn(&str) -> Option<Condition>> Parser<'_, C> {
    fn peek(&self) -> Option<Token> {
        self.tokens.get(self.next).copied()
    }

    /// `and || and || …`
    fn any(&mut self, depth: usize) -> Result<Expr, Problem> {
        let mut sides = vec![self.all(depth)?];
        while let Some(Token::Or(_)) = self.peek() {
            self.next += 1;
            sides.push(self.all(depth)?);
        }
        Ok(match sides.len() {
            1 => sides.remove(0),
            _ => Expr::Any(sides),
        })
    }

    /// `one && one && …`
    fn all(&mut self, depth: usize) -> Result<Expr, Problem> {
        let mut sides = vec![self.one(depth)?];
        while let Some(Token::And(_)) = self.peek() {
            self.next += 1;
            sides.push(self.one(depth)?);
        }
        Ok(match sides.len() {
            1 => sides.remove(0),
            _ => Expr::All(sides),
        })
    }

    fn one(&mut self, depth: usize) -> Result<Expr, Problem> {
        let token = self.peek();
        self.next += 1;
        match token {
            // Only before a bracket ([`negates`]).
            Some(Token::Not(_)) => self.one(depth).map(|e| Expr::Not(Box::new(e))),
            Some(Token::Open(at)) => {
                if depth == DEEPEST {
                    return problem(at, at + 1, format!("Brackets go at most {DEEPEST} deep"));
                }
                let inside = self.any(depth + 1)?;
                match self.peek() {
                    Some(Token::Close(_)) => {
                        self.next += 1;
                        Ok(inside)
                    }
                    Some(Token::Leaf(from, to)) => {
                        problem(from, to, "&& or || is missing before this")
                    }
                    _ => problem(at, at + 1, "This bracket is not closed"),
                }
            }
            // The sign or bracket that stands where a condition belongs is what is marked.
            Some(Token::Leaf(from, to)) if from == to => {
                let rest = &self.part[from..];
                let sign = if rest.starts_with("&&") || rest.starts_with("||") {
                    2
                } else {
                    rest.chars().next().map_or(0, char::len_utf8)
                };
                problem(
                    from,
                    from + sign,
                    "A condition is missing before this, like Level>=60",
                )
            }
            Some(Token::Leaf(from, to)) => {
                self.leaves += 1;
                if self.leaves > MOST_LEAVES {
                    return problem(
                        from,
                        to,
                        format!(
                            "One part holds at most {MOST_LEAVES} conditions: put the rest after a comma"
                        ),
                    );
                }
                let leaf = &self.part[from..to];
                match (self.condition)(leaf) {
                    Some(c) => Ok(Expr::Is(c)),
                    None => {
                        let (a, b, message) = why_not(leaf, self.columns);
                        problem(from + a, from + b, message)
                    }
                }
            }
            Some(Token::Close(at)) => {
                problem(at, at + 1, "A condition is missing before this bracket")
            }
            Some(Token::And(at) | Token::Or(at)) => {
                problem(at, at + 2, "A condition is missing before this sign")
            }
            None => {
                // The sign the part ends on, else its last character.
                let end = self.part.len();
                let from = match self.tokens.last() {
                    Some(Token::And(at) | Token::Or(at)) => *at,
                    _ => self.part.char_indices().next_back().map_or(0, |(i, _)| i),
                };
                problem(from, end, "A condition is missing after this")
            }
        }
    }
}

/// Why `leaf` is no condition, and which of its bytes say so.
fn why_not(leaf: &str, columns: &[ColumnView]) -> (usize, usize, String) {
    // The sign that comes first; of two at one place the longer (`>=` before `>`).
    let sign = SIGNS
        .iter()
        .filter_map(|s| leaf.find(s).map(|at| (at, *s)))
        .min_by_key(|&(at, s)| (at, std::cmp::Reverse(s.len())));
    let Some((at, sign)) = sign else {
        let message = format!(
            "“{leaf}” is not a condition: write a column, a sign and a value, like Level>=60. Text to look for goes in its own part, after a comma"
        );
        return (0, leaf.len(), message);
    };
    let left = leaf[..at].trim();
    if left.is_empty() {
        return (
            at,
            at + sign.len(),
            format!("A column is missing before {sign}"),
        );
    }
    if Left::parse(left, columns).is_none() {
        let message = format!("“{left}” is not a column of this list");
        return (0, left.len(), message);
    }
    let value = leaf[at + sign.len()..].trim();
    let from = leaf.len() - leaf[at + sign.len()..].trim_start().len();
    (
        from.min(leaf.len()),
        leaf.len(),
        format!("“{value}” is not what {sign} takes: numbers and ranges, like 5|20..30"),
    )
}

/// `part` as an expression. `condition` reads one leaf as the filter grammar does.
pub(super) fn parse(
    part: &str,
    condition: &impl Fn(&str) -> Option<Condition>,
    columns: &[ColumnView],
) -> Parsed {
    let tokens = tokens(part);
    let is_condition =
        |t: &Token| matches!(*t, Token::Leaf(a, b) if condition(&part[a..b]).is_some());
    if !tokens.iter().any(is_condition) {
        return Parsed::Plain;
    }
    let mut p = Parser {
        part,
        tokens,
        next: 0,
        leaves: 0,
        condition,
        columns,
    };
    let read = p.any(0).and_then(|expr| match p.peek() {
        None => Ok(expr),
        Some(Token::Close(at)) => problem(at, at + 1, "This bracket closes nothing"),
        Some(Token::Leaf(from, to)) => problem(from, to, "&& or || is missing before this"),
        Some(Token::Open(at) | Token::Not(at) | Token::And(at) | Token::Or(at)) => {
            problem(at, at + 1, "This is not expected here")
        }
    });
    match read {
        Ok(expr) => Parsed::Expr(expr),
        Err(p) => Parsed::Problem(p),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cut(part: &str) -> Vec<String> {
        tokens(part)
            .into_iter()
            .map(|t| match t {
                Token::Open(_) => "(".to_owned(),
                Token::Close(_) => ")".to_owned(),
                Token::Not(_) => "!".to_owned(),
                Token::And(_) => "&&".to_owned(),
                Token::Or(_) => "||".to_owned(),
                Token::Leaf(a, b) => part[a..b].to_owned(),
            })
            .collect()
    }

    #[test]
    fn a_part_is_cut_at_signs_and_brackets_outside_quotes() {
        assert_eq!(
            cut("Level>=60 && (Country=0 || Country=2)"),
            ["Level>=60", "&&", "(", "Country=0", "||", "Country=2", ")"]
        );
        assert_eq!(cut("!(a=1)&&b!=2"), ["!", "(", "a=1", ")", "&&", "b!=2"]);
        assert_eq!(
            cut(r#"name~"a && (b)" && x=1"#),
            [r#"name~"a && (b)""#, "&&", "x=1"]
        );
        assert_eq!(
            cut("name~f(x) || ((a=1))"),
            ["name~f(x)", "||", "(", "(", "a=1", ")", ")"]
        );
        assert_eq!(cut("a=1 &&"), ["a=1", "&&"]);
        assert_eq!(cut("a=1 && && b=2"), ["a=1", "&&", "", "&&", "b=2"]);
        assert_eq!(cut("(a=1) b=2"), ["(", "a=1", ")", "b=2"]);
    }

    #[test]
    fn only_a_part_with_and_or_an_opening_bracket_may_be_an_expression() {
        for yes in ["a=1 && b=2", "(a=1)", "!(a=1)", "! (a=1)", "a=1&&b=2"] {
            assert!(looks_like(yes), "{yes}");
        }
        for no in [
            "a=1 || b=2",
            "name~(x)",
            r#"name~"a && b""#,
            "a!=1",
            "plain text",
            "",
        ] {
            assert!(!looks_like(no), "{no}");
        }
    }
}
