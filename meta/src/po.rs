// Copyright 2026 Roberto Leinardi.
//
// This program is free software: you can redistribute it and/or modify
// it under the terms of the GNU General Public License as published by
// the Free Software Foundation, either version 3 of the License, or
// (at your option) any later version.
//
// This program is distributed in the hope that it will be useful,
// but WITHOUT ANY WARRANTY; without even the implied warranty of
// MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE.  See the
// GNU General Public License for more details.
//
// You should have received a copy of the GNU General Public License
// along with this program.  If not, see <https://www.gnu.org/licenses/>.

//! Gettext catalogs: a small reader of `.po` files and the evaluator of their `Plural-Forms`, for what
//! `msgfmt --check` does not see (`tests/translations.rs`).

use std::collections::BTreeMap;

/// The translation of an entry.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Translation {
    /// `msgstr`.
    Singular(String),
    /// `msgstr[n]`, by `n`.
    Plural(BTreeMap<usize, String>),
}

/// One message of a catalog or of the template.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    /// `msgctxt`.
    pub context: Option<String>,
    /// `msgid`.
    pub msgid: String,
    /// `msgid_plural`.
    pub plural: Option<String>,
    /// The translation.
    pub translation: Translation,
    /// Marked `fuzzy`: gettext does not use it.
    pub fuzzy: bool,
}

/// The entry being read.
#[derive(Debug, Default)]
struct Draft {
    context: Option<String>,
    msgid: Option<String>,
    plural: Option<String>,
    singular: Option<String>,
    forms: BTreeMap<usize, String>,
    fuzzy: bool,
}

/// The string a continuation line adds to.
#[derive(Clone, Copy, Debug)]
enum Field {
    Context,
    Msgid,
    Plural,
    Singular,
    Form(usize),
}

impl Field {
    /// The field `keyword` starts.
    fn of(keyword: &str) -> Option<Self> {
        Some(match keyword {
            "msgctxt" => Self::Context,
            "msgid" => Self::Msgid,
            "msgid_plural" => Self::Plural,
            "msgstr" => Self::Singular,
            _ => {
                let index = keyword.strip_prefix("msgstr[")?.strip_suffix(']')?;
                Self::Form(index.parse().ok()?)
            }
        })
    }
}

impl Draft {
    /// The text of `field`, to write to.
    fn text(&mut self, field: Field) -> &mut Option<String> {
        match field {
            Field::Context => &mut self.context,
            Field::Msgid => &mut self.msgid,
            Field::Plural => &mut self.plural,
            Field::Singular | Field::Form(_) => &mut self.singular,
        }
    }

    /// Starts `field` with `text`.
    fn start(&mut self, field: Field, text: String) -> Result<(), String> {
        let previous = if let Field::Form(index) = field {
            self.forms.insert(index, text)
        } else {
            self.text(field).replace(text)
        };
        match previous {
            Some(_) => Err(format!("{field:?} given twice")),
            None => Ok(()),
        }
    }

    /// Adds `text` to `field`.
    fn extend(&mut self, field: Field, text: &str) {
        let value = if let Field::Form(index) = field {
            self.forms.get_mut(&index)
        } else {
            self.text(field).as_mut()
        };
        if let Some(value) = value {
            value.push_str(text);
        }
    }

    /// Whether the translation has begun, so a new message starts another entry.
    fn has_translation(&self) -> bool {
        self.singular.is_some() || !self.forms.is_empty()
    }

    /// The entry, or `None` when nothing was read.
    fn finish(self) -> Result<Option<Entry>, String> {
        let Some(msgid) = self.msgid else {
            return if self.context.is_some() || self.has_translation() {
                Err("an entry without a msgid".to_owned())
            } else {
                Ok(None)
            };
        };
        let translation = match (self.singular, self.forms.is_empty()) {
            (Some(text), true) => Translation::Singular(text),
            (None, false) => Translation::Plural(self.forms),
            (Some(_), false) => return Err(format!("{msgid:?} has msgstr and msgstr[n]")),
            (None, true) => return Err(format!("{msgid:?} has no msgstr")),
        };
        Ok(Some(Entry {
            context: self.context,
            msgid,
            plural: self.plural,
            translation,
            fuzzy: self.fuzzy,
        }))
    }
}

/// The text of the quoted string `quoted`.
fn unquote(quoted: &str) -> Result<String, String> {
    let inner = quoted
        .strip_prefix('"')
        .and_then(|rest| rest.strip_suffix('"'))
        .ok_or_else(|| format!("not a quoted string: {quoted}"))?;
    let mut text = String::with_capacity(inner.len());
    let mut characters = inner.chars();
    while let Some(character) = characters.next() {
        if character != '\\' {
            text.push(character);
            continue;
        }
        text.push(match characters.next() {
            Some('n') => '\n',
            Some('t') => '\t',
            Some(same @ ('"' | '\\')) => same,
            other => return Err(format!("unknown escape {other:?} in {quoted}")),
        });
    }
    Ok(text)
}

/// The entries of the catalog `text`, the header (an empty msgid) included. Obsolete entries
/// (`#~`) are comments.
///
/// # Errors
///
/// The number of the line that is not PO, or that ends a broken entry, and why.
pub fn parse(text: &str) -> Result<Vec<Entry>, String> {
    let mut entries = Vec::new();
    let mut draft = Draft::default();
    let mut field = None;
    for (index, line) in text.lines().enumerate() {
        let failed = |problem: String| format!("line {}: {problem}", index + 1);
        let line = line.trim();
        let continues = line.starts_with('"');
        let keyword = line
            .split_once(' ')
            .filter(|_| !continues && !line.starts_with('#'));
        let starts =
            line.is_empty() || !continues && !line.starts_with("msgstr") && draft.has_translation();
        if starts {
            field = None;
            entries.extend(std::mem::take(&mut draft).finish().map_err(failed)?);
        }
        if continues {
            let field = field.ok_or_else(|| failed("a string on its own".to_owned()))?;
            draft.extend(field, &unquote(line).map_err(failed)?);
        } else if let Some(flags) = line.strip_prefix("#,") {
            draft.fuzzy |= flags.split(',').any(|flag| flag.trim() == "fuzzy");
        } else if let Some((keyword, quoted)) = keyword {
            let started =
                Field::of(keyword).ok_or_else(|| failed(format!("unknown keyword {keyword}")))?;
            let text = unquote(quoted.trim()).map_err(failed)?;
            draft.start(started, text).map_err(failed)?;
            field = Some(started);
        } else if !line.is_empty() && !line.starts_with('#') {
            return Err(failed(format!("not PO: {line}")));
        }
    }
    entries.extend(draft.finish()?);
    Ok(entries)
}

/// The value of `field` in the header of `entries`.
#[must_use]
pub fn header<'entries>(entries: &'entries [Entry], field: &str) -> Option<&'entries str> {
    let header = entries
        .iter()
        .find(|entry| entry.msgid.is_empty() && entry.context.is_none())?;
    let Translation::Singular(text) = &header.translation else {
        return None;
    };
    text.lines()
        .find_map(|line| line.strip_prefix(field)?.strip_prefix(':'))
        .map(str::trim)
}

/// The `Plural-Forms` of a catalog.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PluralForms {
    /// How many forms there are.
    pub count: usize,
    tokens: Vec<Token>,
}

/// A token of a plural expression.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Token {
    Number(u64),
    /// `n`.
    Count,
    Operator(&'static str),
}

/// The operators, the longer ones first.
const OPERATORS: [&str; 18] = [
    "||", "&&", "==", "!=", "<=", ">=", "<", ">", "!", "+", "-", "*", "/", "%", "?", ":", "(", ")",
];

/// The binary operators by precedence, the loosest first.
const LEVELS: [&[&str]; 6] = [
    &["||"],
    &["&&"],
    &["==", "!="],
    &["<", ">", "<=", ">="],
    &["+", "-"],
    &["*", "/", "%"],
];

/// The tokens of `expression`.
fn tokenize(expression: &str) -> Result<Vec<Token>, String> {
    let mut tokens = Vec::new();
    let mut rest = expression.trim_start();
    while let Some(first) = rest.chars().next() {
        let length = if first == 'n' {
            tokens.push(Token::Count);
            1
        } else if first.is_ascii_digit() {
            let digits = rest
                .find(|character: char| !character.is_ascii_digit())
                .unwrap_or(rest.len());
            let number = rest[..digits].parse().map_err(|_| "a number too large")?;
            tokens.push(Token::Number(number));
            digits
        } else {
            let operator = OPERATORS
                .into_iter()
                .find(|operator| rest.starts_with(operator))
                .ok_or_else(|| format!("unknown token at {rest:?}"))?;
            tokens.push(Token::Operator(operator));
            operator.len()
        };
        rest = rest[length..].trim_start();
    }
    Ok(tokens)
}

/// The evaluation of a plural expression for one number. Every operand is read, and has no value when
/// it divides by zero; that matters only where C would evaluate the operand.
struct Evaluation<'tokens> {
    tokens: &'tokens [Token],
    number: u64,
}

impl Evaluation<'_> {
    /// Takes the next token when it is one of `operators`.
    fn take(&mut self, operators: &[&str]) -> Option<&'static str> {
        let Some((Token::Operator(operator), rest)) = self.tokens.split_first() else {
            return None;
        };
        operators.contains(operator).then(|| {
            self.tokens = rest;
            *operator
        })
    }

    fn expect(&mut self, operator: &str) -> Result<(), String> {
        self.take(&[operator])
            .map(|_| ())
            .ok_or_else(|| format!("expected {operator:?} at {:?}", self.tokens))
    }

    fn conditional(&mut self) -> Result<Option<u64>, String> {
        let condition = self.binary(0)?;
        if self.take(&["?"]).is_none() {
            return Ok(condition);
        }
        let yes = self.conditional()?;
        self.expect(":")?;
        let no = self.conditional()?;
        Ok(condition.and_then(|condition| if condition == 0 { no } else { yes }))
    }

    fn binary(&mut self, level: usize) -> Result<Option<u64>, String> {
        let Some(operators) = LEVELS.get(level) else {
            return self.primary();
        };
        let mut left = self.binary(level + 1)?;
        while let Some(operator) = self.take(operators) {
            let right = self.binary(level + 1)?;
            left = apply(operator, left, right);
        }
        Ok(left)
    }

    fn primary(&mut self) -> Result<Option<u64>, String> {
        if self.take(&["!"]).is_some() {
            return Ok(self.primary()?.map(|value| u64::from(value == 0)));
        }
        if self.take(&["("]).is_some() {
            let value = self.conditional()?;
            self.expect(")")?;
            return Ok(value);
        }
        let (token, rest) = self
            .tokens
            .split_first()
            .ok_or("the expression ends early")?;
        self.tokens = rest;
        match token {
            Token::Number(number) => Ok(Some(*number)),
            Token::Count => Ok(Some(self.number)),
            Token::Operator(operator) => Err(format!("unexpected {operator:?}")),
        }
    }
}

/// `left operator right`, as C computes it on unsigned numbers; `None` when an operand it evaluates has
/// no value, or for a division by zero.
fn apply(operator: &str, left: Option<u64>, right: Option<u64>) -> Option<u64> {
    let left = left?;
    // C does not evaluate the right operand when the left one decides.
    match operator {
        "||" if left != 0 => return Some(1),
        "&&" if left == 0 => return Some(0),
        _ => {}
    }
    let right = right?;
    Some(match operator {
        "||" | "&&" => u64::from(right != 0),
        "==" => u64::from(left == right),
        "!=" => u64::from(left != right),
        "<" => u64::from(left < right),
        ">" => u64::from(left > right),
        "<=" => u64::from(left <= right),
        ">=" => u64::from(left >= right),
        "+" => left.wrapping_add(right),
        "-" => left.wrapping_sub(right),
        "*" => left.wrapping_mul(right),
        "/" => left.checked_div(right)?,
        "%" => left.checked_rem(right)?,
        _ => return None,
    })
}

impl PluralForms {
    /// Reads the value of a `Plural-Forms` header, `nplurals=N; plural=EXPRESSION;`.
    ///
    /// # Errors
    ///
    /// What is wrong with it.
    pub fn parse(value: &str) -> Result<Self, String> {
        let malformed = || format!("not \"nplurals=N; plural=EXPRESSION;\": {value:?}");
        let (count, expression) = value
            .strip_prefix("nplurals=")
            .and_then(|rest| rest.split_once(';'))
            .ok_or_else(malformed)?;
        let expression = expression
            .trim()
            .strip_prefix("plural=")
            .and_then(|rest| rest.strip_suffix(';'))
            .ok_or_else(malformed)?;
        Ok(Self {
            count: count.trim().parse().map_err(|_| malformed())?,
            tokens: tokenize(expression)?,
        })
    }

    /// The form of `number`.
    ///
    /// # Errors
    ///
    /// The expression is malformed, or names a form that does not exist.
    pub fn form(&self, number: u64) -> Result<usize, String> {
        let mut evaluation = Evaluation {
            tokens: &self.tokens,
            number,
        };
        let value = evaluation.conditional()?;
        if !evaluation.tokens.is_empty() {
            return Err(format!("unexpected {:?}", evaluation.tokens));
        }
        let value = value.ok_or_else(|| format!("{number} divides by zero"))?;
        usize::try_from(value)
            .ok()
            .filter(|form| *form < self.count)
            .ok_or_else(|| format!("{number} takes form {value} of {}", self.count))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_catalog_is_read_with_its_contexts_plurals_and_escapes() {
        let entries = parse(
            "# comment\nmsgid \"\"\nmsgstr \"\"\n\"Language: ru\\n\"\n\n#, fuzzy, c-format\nmsgctxt \"menu\"\n\
             msgid \"a \\\"b\\\"\"\nmsgstr \"в\"\nmsgid \"one\"\nmsgid_plural \"many\"\n\
             msgstr[0] \"x\"\nmsgstr[1] \"\"\n\"y\"\n\n#~ msgid \"old\"\n#~ msgstr \"\"\n",
        )
        .unwrap();
        assert_eq!(header(&entries, "Language"), Some("ru"));
        assert_eq!(entries.len(), 3);
        assert_eq!(entries[1].context.as_deref(), Some("menu"));
        assert_eq!(entries[1].msgid, "a \"b\"");
        assert!(entries[1].fuzzy && !entries[2].fuzzy);
        assert_eq!(entries[2].plural.as_deref(), Some("many"));
        let forms = BTreeMap::from([(0, "x".to_owned()), (1, "y".to_owned())]);
        assert_eq!(entries[2].translation, Translation::Plural(forms));
    }

    #[test]
    fn what_is_not_po_is_refused() {
        for text in [
            "msgid \"a\"\n",
            "msgstr \"a\"\n",
            "\"a\"\n",
            "msgid a\nmsgstr \"\"\n",
            "msgid \"a\"\nmsgstr \"b\"\nmsgstr \"c\"\n",
            "msgid \"a\"\nmsgstr \"b\"\nmsgstr[0] \"c\"\n",
            "msgid \"a\\q\"\nmsgstr \"\"\n",
            "hello\n",
        ] {
            assert!(parse(text).is_err(), "{text}");
        }
    }

    #[test]
    fn a_plural_expression_is_evaluated_as_c_does() {
        let russian = PluralForms::parse(
            "nplurals=3; plural=(n%10==1 && n%100!=11 ? 0 : n%10>=2 && n%10<=4 && (n%100<10 || n%100>=20) ? 1 : 2);",
        )
        .unwrap();
        let forms: Vec<usize> = [0, 1, 2, 5, 11, 21, 22, 25]
            .map(|number| russian.form(number).unwrap())
            .into();
        assert_eq!(forms, [2, 0, 1, 2, 2, 0, 1, 2]);
        let only = PluralForms::parse("nplurals=1; plural=0;").unwrap();
        assert_eq!(only.form(7), Ok(0));
    }

    #[test]
    fn every_way_to_write_a_plural_expression_gives_the_same_forms() {
        for value in [
            "nplurals=2; plural=n != 1;",
            "nplurals=2; plural=!(n == 1);",
            // Unsigned: 0 - 1 is the largest number, not an error.
            "nplurals=2; plural=(n - 1) != 0;",
            // The branch and the operands that C does not evaluate may divide by zero.
            "nplurals=2; plural=n == 1 ? 0 : 1 / (n != 1);",
            "nplurals=2; plural=n != 1 && 1 / (n != 1);",
            "nplurals=2; plural=!(n == 1 || !(1 / (n != 1)));",
        ] {
            let forms = PluralForms::parse(value).unwrap();
            for (number, form) in [(0, 1), (1, 0), (2, 1), (21, 1)] {
                assert_eq!(forms.form(number), Ok(form), "{value} for {number}");
            }
        }
    }

    #[test]
    fn a_broken_plural_expression_is_refused() {
        for value in [
            "",
            "nplurals=2;",
            "nplurals=x; plural=0;",
            "nplurals=1; plural=m;",
        ] {
            assert!(PluralForms::parse(value).is_err(), "{value}");
        }
        for value in [
            "nplurals=2; plural=n;",
            "nplurals=2; plural=(n != 1;",
            "nplurals=2; plural=n != 1 1;",
            "nplurals=2; plural=n % 0;",
        ] {
            let forms = PluralForms::parse(value).unwrap();
            assert!(forms.form(5).is_err(), "{value}");
        }
    }
}
