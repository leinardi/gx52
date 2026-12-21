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

//! The translations.
//!
//! Translatable Rust sources keep each string on one line. The template is extracted from them as C
//! (`scripts/i18n.sh`), and C keeps the indentation after a `\` line continuation that Rust drops, so
//! such a string's msgid never matches the text the app looks up: it is never translated.
//!
//! Every catalog of `po/` is complete and has the shape of the committed template, `po/gx52.pot`,
//! which `scripts/i18n.sh check` holds to the sources. `msgfmt --check` knows nothing of the `{name}`
//! placeholders, and it and `msgcmp` both accept a singular entry where the template has a plural, so
//! the rules are here.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;

use meta::po::{self, Entry, PluralForms, Translation};
use meta::{edited, repo};
use repo_meta::flatpak::string_continuation_problems;
use repo_meta::{Problem, report};

/// The Rust files of po/POTFILES.in, with their texts.
fn translatable() -> Vec<(String, String)> {
    let files: Vec<String> = repo()
        .read("po/POTFILES.in")
        .lines()
        .filter(|line| line.starts_with("src/"))
        .map(str::to_owned)
        .collect();
    repo().read_all(&files)
}

#[test]
fn translatable_sources_have_no_string_continuations() {
    let problems = string_continuation_problems(&translatable());
    assert!(problems.is_empty(), "{}", report(&problems));
}

/// The negative control: a continued string added to a real source.
#[test]
fn a_continued_string_is_refused() {
    let mut sources = translatable();
    sources[0]
        .1
        .push_str("\nconst TEXT: &str = \"it may \\\n    never be translated\";\n");
    let problems = string_continuation_problems(&sources);
    assert_eq!(problems.len(), 1, "{}", report(&problems));
}

/// The committed template.
const TEMPLATE: &str = "po/gx52.pot";

/// The numbers whose plural forms [`EXPECTED_FORMS`] lists.
const NUMBERS: [u64; 8] = [0, 1, 2, 5, 11, 21, 22, 25];

/// The plural form each number of [`NUMBERS`] takes, by language. A new language needs its row.
const EXPECTED_FORMS: [(&str, [usize; 8]); 12] = [
    ("cs", [2, 0, 1, 2, 2, 2, 2, 2]),
    ("de", [1, 0, 1, 1, 1, 1, 1, 1]),
    ("es", [1, 0, 1, 1, 1, 1, 1, 1]),
    ("fr", [0, 0, 1, 1, 1, 1, 1, 1]),
    ("it", [1, 0, 1, 1, 1, 1, 1, 1]),
    ("nl", [1, 0, 1, 1, 1, 1, 1, 1]),
    ("pl", [2, 0, 1, 2, 2, 2, 1, 2]),
    ("pt_BR", [0, 0, 1, 1, 1, 1, 1, 1]),
    ("ru", [2, 0, 1, 2, 2, 0, 1, 2]),
    ("sv", [1, 0, 1, 1, 1, 1, 1, 1]),
    ("uk", [2, 0, 1, 2, 2, 0, 1, 2]),
    ("zh_CN", [0; 8]),
];

/// The context of the text put between the items of a list, which follows the language's own
/// punctuation: `, ` in English, `、` in Chinese.
const LIST_SEPARATOR: &str = "list separator";

/// The placeholder a form may leave out when it is used for one number only ("One profile").
const COUNT: &str = "{count}";

/// How far the plural expression is evaluated to see how many numbers take each form.
const LAST_NUMBER: u64 = 1000;

/// What names a message.
type Key = (Option<String>, String);

fn key(entry: &Entry) -> Key {
    (entry.context.clone(), entry.msgid.clone())
}

/// The placeholders of `text`: `{name}`, `{count}`.
fn placeholders(text: &str) -> BTreeSet<&str> {
    text.match_indices('{')
        .filter_map(|(start, _)| {
            let end = start + text[start..].find('}')?;
            let name = &text[start + 1..end];
            let valid = !name.is_empty()
                && name
                    .chars()
                    .all(|character| character.is_ascii_lowercase() || character == '_');
            valid.then(|| &text[start..=end])
        })
        .collect()
}

/// How many mnemonic marks `text` has: its underscores outside the placeholders.
fn mnemonics(text: &str) -> usize {
    let inside: usize = placeholders(text)
        .into_iter()
        .map(|name| name.matches('_').count() * text.matches(name).count())
        .sum();
    text.matches('_').count() - inside
}

/// The whitespace `text` starts and ends with.
fn edges(text: &str) -> (&str, &str) {
    let start = text.len() - text.trim_start().len();
    let end = text.trim_end().len();
    (&text[..start], &text[end.max(start)..])
}

/// What is wrong with `text`, a translation of `english`, whatever its number.
fn text_problems(entry: &Entry, english: &str, text: &str) -> Vec<String> {
    if text.trim().is_empty() {
        return vec!["is empty".to_owned()];
    }
    if entry.context.as_deref() == Some(LIST_SEPARATOR) {
        return if text.contains('\n') {
            vec!["is no list separator: it has a line break".to_owned()]
        } else {
            Vec::new()
        };
    }
    let mut problems = Vec::new();
    if mnemonics(text) != mnemonics(english) {
        problems.push(format!("has {} mnemonics (_)", mnemonics(text)));
    }
    if edges(text) != edges(english) {
        problems.push("starts or ends with other whitespace".to_owned());
    }
    if text.trim_end().ends_with('…') != english.trim_end().ends_with('…') {
        problems.push("differs in the final …".to_owned());
    }
    if english.ends_with(';') && !text.ends_with(';') {
        problems.push("does not end with a semicolon".to_owned());
    }
    problems
}

/// What is wrong with the placeholders of `text`, where `wanted` are the message's, and
/// `optional` one it may leave out.
fn placeholder_problems(
    text: &str,
    wanted: &BTreeSet<&str>,
    optional: Option<&str>,
) -> Vec<String> {
    if text.trim().is_empty() {
        // Reported as empty.
        return Vec::new();
    }
    let found = placeholders(text);
    let missing = wanted
        .difference(&found)
        .filter(|name| optional != Some(**name))
        .map(|name| format!("has no {name}"));
    let unknown = found
        .difference(wanted)
        .map(|name| format!("has {name}, which the English has not"));
    missing.chain(unknown).collect()
}

/// How many of the numbers up to [`LAST_NUMBER`] take each form.
fn numbers_per_form(forms: &PluralForms) -> Result<Vec<usize>, String> {
    let mut uses = vec![0; forms.count];
    for number in 0..=LAST_NUMBER {
        uses[forms.form(number)?] += 1;
    }
    Ok(uses)
}

/// What is wrong with `entry`, the translation of the template's `english`; `uses` is
/// [`numbers_per_form`].
fn entry_problems(english: &Entry, entry: &Entry, uses: &[usize]) -> Vec<String> {
    let mut problems = Vec::new();
    if entry.fuzzy {
        problems.push("is fuzzy".to_owned());
    }
    let mut wanted = placeholders(&english.msgid);
    match (&english.plural, &entry.translation) {
        (None, Translation::Singular(text)) if entry.plural.is_none() => {
            problems.extend(text_problems(english, &english.msgid, text));
            problems.extend(placeholder_problems(text, &wanted, None));
        }
        (Some(plural), Translation::Plural(forms)) if entry.plural.as_ref() == Some(plural) => {
            // Of both English forms: a singular may leave the number out.
            wanted.extend(placeholders(plural));
            if !forms.keys().copied().eq(0..uses.len()) {
                let found: Vec<usize> = forms.keys().copied().collect();
                problems.push(format!("has the forms {found:?}, not {}", uses.len()));
            }
            for (index, text) in forms {
                let optional = (uses.get(*index) == Some(&1)).then_some(COUNT);
                let found = text_problems(english, &english.msgid, text)
                    .into_iter()
                    .chain(placeholder_problems(text, &wanted, optional));
                problems.extend(found.map(|problem| format!("form {index} {problem}")));
            }
        }
        _ => problems.push("is a singular where the template has a plural, or the reverse".into()),
    }
    problems
}

/// The `Plural-Forms` of the catalog of `language`, and how many numbers take each form.
fn plural_uses(language: &str, entries: &[Entry]) -> Result<Vec<usize>, String> {
    let value = po::header(entries, "Plural-Forms").ok_or("no Plural-Forms")?;
    let forms = PluralForms::parse(value)?;
    let (_, expected) = EXPECTED_FORMS
        .iter()
        .find(|(known, _)| *known == language)
        .ok_or("no row in EXPECTED_FORMS (meta/tests/translations.rs)")?;
    for (number, expected) in NUMBERS.into_iter().zip(expected) {
        let form = forms.form(number)?;
        if form != *expected {
            return Err(format!("{number} takes plural form {form}, not {expected}"));
        }
    }
    numbers_per_form(&forms)
}

/// Every difference between `catalog`, the text of the catalog of `language`, and what `template`
/// asks for.
fn catalog_problems(language: &str, template: &str, catalog: &str) -> Vec<Problem> {
    let path = format!("po/{language}.po");
    let (template, entries) = match (po::parse(template), po::parse(catalog)) {
        (Ok(template), Ok(entries)) => (template, entries),
        (Err(problem), _) => return vec![Problem::at(TEMPLATE, problem)],
        (_, Err(problem)) => return vec![Problem::at(path, problem)],
    };
    if template.len() < 2 {
        return vec![Problem::at(
            TEMPLATE,
            "no messages: the check would pass on nothing",
        )];
    }
    let mut problems = Vec::new();
    if po::header(&entries, "Language") != Some(language) {
        problems.push(Problem::at(
            &path,
            format!("its Language is not {language}"),
        ));
    }
    let uses = match plural_uses(language, &entries) {
        Ok(uses) => uses,
        Err(problem) => return vec![Problem::at(path, problem)],
    };
    let mut translated = BTreeMap::new();
    for entry in entries.iter().filter(|entry| !entry.msgid.is_empty()) {
        if translated.insert(key(entry), entry).is_some() {
            problems.push(Problem::at(
                &path,
                format!("{:?} is there twice", entry.msgid),
            ));
        }
    }
    for english in template.iter().filter(|entry| !entry.msgid.is_empty()) {
        let found = match translated.remove(&key(english)) {
            Some(entry) => entry_problems(english, entry, &uses),
            None => vec!["is missing: run make i18n-update".to_owned()],
        };
        problems.extend(
            found
                .into_iter()
                .map(|problem| Problem::at(&path, format!("{:?} {problem}", english.msgid))),
        );
    }
    problems.extend(
        translated
            .into_values()
            .map(|entry| Problem::at(&path, format!("{:?} is not in the template", entry.msgid))),
    );
    problems
}

/// The languages `linguas`, the text of `po/LINGUAS`, names.
fn languages(linguas: &str) -> Vec<&str> {
    linguas
        .lines()
        .filter(|line| !line.starts_with('#'))
        .flat_map(str::split_whitespace)
        .collect()
}

/// Every difference between the languages of `linguas` and the catalogs, `files` being the names
/// in `po/`.
fn linguas_problems(linguas: &str, files: &BTreeSet<String>) -> Vec<Problem> {
    let named: BTreeSet<&str> = languages(linguas).into_iter().collect();
    let present: BTreeSet<&str> = files
        .iter()
        .filter_map(|name| name.strip_suffix(".po"))
        .collect();
    // With no language, every check of a catalog would pass without checking anything.
    let empty = named
        .is_empty()
        .then(|| Problem::at("po/LINGUAS", "names no language".to_owned()));
    empty
        .into_iter()
        .chain(named.symmetric_difference(&present).map(|language| {
            Problem::at(
                "po/LINGUAS",
                format!("{language} is only in one of LINGUAS and po/*.po"),
            )
        }))
        .collect()
}

#[test]
fn linguas_names_every_catalog() {
    let files = fs::read_dir(repo().path("po"))
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect();
    let problems = linguas_problems(&repo().read("po/LINGUAS"), &files);
    assert!(problems.is_empty(), "{}", report(&problems));
}

#[test]
fn a_catalog_linguas_does_not_name_is_refused() {
    let files = BTreeSet::from(["de.po", "gx52.pot"].map(str::to_owned));
    assert_eq!(linguas_problems("# comment\nde\n", &files), []);
    let problems = linguas_problems("de\nfr\n", &files);
    assert_eq!(problems.len(), 1, "{}", report(&problems));
    let problems = linguas_problems("nl\n", &files);
    assert_eq!(problems.len(), 2, "{}", report(&problems));
}

#[test]
fn a_linguas_without_a_language_is_refused() {
    let files = BTreeSet::from(["gx52.pot".to_owned()]);
    for linguas in ["", "# comment\n"] {
        let problems = linguas_problems(linguas, &files);
        assert_eq!(problems.len(), 1, "{}", report(&problems));
    }
}

#[test]
fn every_catalog_is_complete_and_has_the_shape_of_the_template() {
    let template = repo().read(TEMPLATE);
    let linguas = repo().read("po/LINGUAS");
    let problems: Vec<Problem> = languages(&linguas)
        .into_iter()
        .flat_map(|language| {
            let catalog = repo().read(&format!("po/{language}.po"));
            catalog_problems(language, &template, &catalog)
        })
        .collect();
    assert!(problems.is_empty(), "{}", report(&problems));
}

/// A template with every kind of message.
const SAMPLE_TEMPLATE: &str = r#"
msgid ""
msgstr ""

msgid "_Export…"
msgstr ""

msgid "Reset {name}"
msgstr ""

msgid " · UTC"
msgstr ""

msgid "X52;joystick;"
msgstr ""

msgctxt "list separator"
msgid ", "
msgstr ""

msgid "One profile in {place}"
msgid_plural "{count} profiles in {place}"
msgstr[0] ""
msgstr[1] ""
"#;

const GERMAN: &str = r#"
msgid ""
msgstr ""
"Language: de\n"
"Plural-Forms: nplurals=2; plural=(n != 1);\n"

msgid "_Export…"
msgstr "_Exportieren…"

msgid "Reset {name}"
msgstr "{name} zurücksetzen"

msgid " · UTC"
msgstr " · UTC"

msgid "X52;joystick;"
msgstr "X52;Joystick;"

msgctxt "list separator"
msgid ", "
msgstr ", "

msgid "One profile in {place}"
msgid_plural "{count} profiles in {place}"
msgstr[0] "Ein Profil in {place}"
msgstr[1] "{count} Profile in {place}"
"#;

/// The Russian one is [`GERMAN`] with other plurals: only they matter.
fn russian() -> String {
    let header = edited(GERMAN, "Language: de", "Language: ru");
    let forms = edited(
        &header,
        "nplurals=2; plural=(n != 1);",
        "nplurals=3; plural=(n%10==1 && n%100!=11 ? 0 : n%10>=2 && n%10<=4 && (n%100<10 || n%100>=20) ? 1 : 2);",
    );
    let one = edited(&forms, "Ein Profil", "{count} профиль");
    edited(
        &one,
        "msgstr[1] \"{count} Profile in {place}\"",
        "msgstr[1] \"{count} профиля in {place}\"\nmsgstr[2] \"{count} профилей in {place}\"",
    )
}

/// Asserts that `catalog` has exactly one problem, one that says `expected`.
fn assert_refused(language: &str, catalog: &str, expected: &str) {
    let problems = catalog_problems(language, SAMPLE_TEMPLATE, catalog);
    let text = report(&problems);
    assert_eq!(problems.len(), 1, "{expected}: {text}");
    assert!(text.contains(expected), "{expected}: {text}");
}

#[test]
fn a_sound_catalog_is_accepted() {
    for (language, catalog) in [("de", GERMAN.to_owned()), ("ru", russian())] {
        let problems = catalog_problems(language, SAMPLE_TEMPLATE, &catalog);
        assert!(problems.is_empty(), "{}", report(&problems));
    }
}

#[test]
fn a_chinese_list_separator_needs_no_space() {
    let catalog = edited(GERMAN, "msgstr \", \"", "msgstr \"、\"");
    assert_eq!(catalog_problems("de", SAMPLE_TEMPLATE, &catalog), []);
    let broken = edited(GERMAN, "msgstr \", \"", "msgstr \"\\n\"");
    assert_refused("de", &broken, "is empty");
    let broken = edited(GERMAN, "msgstr \", \"", "msgstr \",\\n-\"");
    assert_refused("de", &broken, "is no list separator");
    let broken = edited(GERMAN, "msgstr \", \"", "msgstr \"{name}\"");
    assert_refused("de", &broken, "has {name}");
}

#[test]
fn an_incomplete_catalog_is_refused() {
    let reset = "msgid \"Reset {name}\"\nmsgstr \"{name} zurücksetzen\"\n";
    assert_refused("de", &edited(GERMAN, reset, ""), "is missing");
    let extra = format!("{reset}\nmsgid \"Old\"\nmsgstr \"Alt\"\n");
    assert_refused(
        "de",
        &edited(GERMAN, reset, &extra),
        "is not in the template",
    );
    let twice = format!("{reset}\n{reset}");
    assert_refused("de", &edited(GERMAN, reset, &twice), "is there twice");
    let fuzzy = format!("#, fuzzy\n{reset}");
    assert_refused("de", &edited(GERMAN, reset, &fuzzy), "is fuzzy");
    assert_refused(
        "de",
        &edited(GERMAN, "\"{name} zurücksetzen\"", "\"\""),
        "is empty",
    );
}

#[test]
fn a_text_unlike_the_english_is_refused() {
    for (from, to, expected) in [
        ("{name} zurücksetzen", "Zurücksetzen", "has no {name}"),
        ("{name} zurücksetzen", "{name} {nome}", "has {nome}"),
        ("_Exportieren…", "Exportieren…", "has 0 mnemonics"),
        ("_Exportieren…", "_Ex_portieren…", "has 2 mnemonics"),
        ("_Exportieren…", "_Exportieren", "differs in the final …"),
        ("msgstr \" · UTC\"", "msgstr \"· UTC\"", "whitespace"),
        ("X52;Joystick;", "X52;Joystick", "semicolon"),
        ("Language: de", "Language: nl", "Language is not de"),
    ] {
        assert_refused("de", &edited(GERMAN, from, to), expected);
    }
}

#[test]
fn a_plural_turned_into_a_singular_is_refused() {
    let start = GERMAN.find("msgid \"One profile").unwrap();
    let singular = format!(
        "{}msgid \"One profile in {{place}}\"\nmsgstr \"Ein Profil in {{place}}\"\n",
        &GERMAN[..start]
    );
    assert_refused(
        "de",
        &singular,
        "is a singular where the template has a plural",
    );
}

#[test]
fn every_plural_form_is_needed() {
    let last = "msgstr[2] \"{count} профилей in {place}\"\n";
    assert_refused(
        "ru",
        &edited(&russian(), last, ""),
        "has the forms [0, 1], not 3",
    );
    let empty = edited(&russian(), last, "msgstr[2] \"\"\n");
    assert_refused("ru", &empty, "form 2 is empty");
}

/// The English singular has no `{count}`, and the German one needs none: it is for 1 only. The
/// Russian one is for 21 too.
#[test]
fn a_form_for_several_numbers_needs_the_count() {
    let without = edited(&russian(), "{count} профиль", "Один профиль");
    assert_refused("ru", &without, "form 0 has no {count}");
    let other = edited(GERMAN, "{count} Profile", "Profile");
    assert_refused("de", &other, "form 1 has no {count}");
    // Only the count may be left out.
    let place = edited(GERMAN, "Ein Profil in {place}", "Ein Profil");
    assert_refused("de", &place, "form 0 has no {place}");
}

#[test]
fn a_wrong_plural_rule_is_refused() {
    let french = edited(GERMAN, "(n != 1)", "(n > 1)");
    assert_refused("de", &french, "0 takes plural form 0, not 1");
    let unknown = edited(GERMAN, "Language: de", "Language: xx");
    assert_refused("xx", &unknown, "EXPECTED_FORMS");
}
