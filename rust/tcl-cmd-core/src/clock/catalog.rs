// tcl-lsp — a language server and toolchain for Tcl
// Copyright (C) 2026 James Deucker (bitwisecook) <https://github.com/bitwisecook>
//
// This program is free software: you can redistribute it and/or modify
// it under the terms of the GNU Affero General Public License as published by
// the Free Software Foundation, either version 3 of the License, or
// (at your option) any later version.
//
// This program is distributed in the hope that it will be useful,
// but WITHOUT ANY WARRANTY; without even the implied warranty of
// MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE.  See the
// GNU Affero General Public License for more details.
//
// You should have received a copy of the GNU Affero General Public License
// along with this program.  If not, see <https://www.gnu.org/licenses/>.
//
// SPDX-License-Identifier: AGPL-3.0-or-later

//! The message catalogues behind `clock`'s `-locale`.
//!
//! Tcl keeps them in `msgcat`, under the namespace `::tcl::clock`. The ones Tcl
//! ships are built in; what a script sets with `::msgcat::mcset` is read from
//! `msgcat`'s own variables and wins over them.

use std::borrow::Cow;
use std::collections::HashMap;
use std::sync::LazyLock;

use tcl_dialect::TclVersion;
use tcl_runtime_api::{GLOBAL_FRAME, VarStore};
use tcl_syntax::list::split_list;
use tcl_syntax::value::ValueOps;

use crate::error::CmdError;

/// Tcl's own catalogues: a `[locale]` line, then one `KEY value` line each.
/// `scripts/codegen/clock-locales.tcl` writes the file.
static SHIPPED: LazyLock<HashMap<&str, &str>> = LazyLock::new(|| {
    include_str!("../../vendor/tcl_clock/locales.txt")
        .split_terminator("\n[")
        .filter_map(|section| {
            let (name, entries) = section.split_once("]\n")?;
            Some((name.trim_start_matches('['), entries))
        })
        .collect()
});

fn shipped(locale: &str, key: &str) -> Option<&'static str> {
    SHIPPED.get(locale)?.lines().find_map(|line| {
        let (name, value) = line.split_once(' ').unwrap_or((line, ""));
        (name == key).then_some(value)
    })
}

/// What differs in the catalogues before a release: 8.5 has the Hebrew eras
/// the wrong way round and doesn't know the Japanese era of 2019.
const EARLIER: [(TclVersion, &str, &str, &str); 3] = [
    (TclVersion::V8_6, "he", "BCE", "לסה\"נ"),
    (TclVersion::V8_6, "he", "CE", "לפסה\"נ"),
    (
        TclVersion::V8_6,
        "ja",
        "LOCALE_ERAS",
        "{-9223372036854775808 西暦 0} {-3061011600 明治 1867} {-1812186000 大正 1911} \
         {-1357635600 昭和 1925} {600220800 平成 1988}",
    ),
];

/// What the Hebrew catalogue of 9.1.0 never sets: reading it stops with an
/// error at the quotes in the name of the first era. Tcl reports that for the
/// first use only, and we don't report it at all.
const UNREAD_HEBREW: [&str; 5] = [
    "BCE",
    "CE",
    "DATE_FORMAT",
    "TIME_FORMAT",
    "DATE_TIME_FORMAT",
];

/// The format groups that stand for other groups, in the order Tcl replaces
/// them: a later one may use any earlier one.
const COMPOSITES: [(&str, Result<&str, &str>); 12] = [
    ("D", Ok("%m/%d/%Y")),
    ("+", Ok("%a %b %e %H:%M:%S %Z %Y")),
    ("EY", Err("LOCALE_YEAR_FORMAT")),
    ("T", Err("TIME_FORMAT_24_SECS")),
    ("R", Err("TIME_FORMAT_24")),
    ("r", Err("TIME_FORMAT_12")),
    ("X", Err("TIME_FORMAT")),
    ("EX", Err("LOCALE_TIME_FORMAT")),
    ("x", Err("DATE_FORMAT")),
    ("Ex", Err("LOCALE_DATE_FORMAT")),
    ("c", Err("DATE_TIME_FORMAT")),
    ("Ec", Err("LOCALE_DATE_TIME_FORMAT")),
];

/// The catalogue of one call: its locale's entries over those of the locales
/// it derives from, down to the root.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Catalog {
    /// `de_at`, `de`, and the root's empty name.
    chain: Vec<String>,
    /// What scripts set, for each locale of the chain.
    set: Vec<Vec<(String, String)>>,
}

impl Catalog {
    /// The root catalogue as Tcl ships it, for a call without `-locale`.
    pub fn root() -> Self {
        Self {
            chain: vec![String::new()],
            set: vec![Vec::new()],
        }
    }

    pub fn shipped(name: &str) -> Self {
        let chain = preferences(name);
        Self {
            set: vec![Vec::new(); chain.len()],
            chain,
        }
    }

    /// The catalogue that `-locale name` selects.
    pub fn load<O, V>(ops: &mut O, name: &str, release: TclVersion) -> Result<Self, CmdError>
    where
        O: ValueOps<Value = V> + VarStore<Value = V>,
    {
        let name = match name {
            "current" | "system" => Cow::Owned(current(ops)),
            _ => Cow::Borrowed(name),
        };
        check_name(&name, release)?;
        let mut catalog = Self::shipped(&name);
        let Some(all) = VarStore::get(ops, GLOBAL_FRAME, "::msgcat::Msgs") else {
            catalog.add_differences(release);
            return Ok(catalog);
        };
        for (locale, set) in catalog.chain.iter().zip(&mut catalog.set) {
            // 8.5's msgcat has the locale outside the namespace.
            let path = if release < TclVersion::V8_6 {
                [locale.as_str(), "::tcl::clock"]
            } else {
                ["::tcl::clock", locale.as_str()]
            };
            let Some(entries) =
                member(ops, &all, path[0]).and_then(|inner| member(ops, &inner, path[1]))
            else {
                continue;
            };
            for (key, value) in ops.dict_pairs(&entries).unwrap_or_default() {
                set.push((ops.as_str(&key).to_string(), ops.as_str(&value).to_string()));
            }
        }
        catalog.add_differences(release);
        Ok(catalog)
    }

    /// Add what other releases have instead, behind what scripts set.
    fn add_differences(&mut self, release: TclVersion) {
        for (until, locale, key, value) in EARLIER {
            if release < until
                && let Some(at) = self.chain.iter().position(|name| name == locale)
            {
                self.set[at].push((key.to_owned(), value.to_owned()));
            }
        }
        if release == TclVersion::V9_1
            && let Some(at) = self.chain.iter().position(|name| name == "he")
        {
            self.set[at].extend(UNREAD_HEBREW.iter().filter_map(|&key| {
                let value = shipped("", key)?;
                Some((key.to_owned(), value.to_owned()))
            }));
        }
    }

    pub fn text(&self, key: &str) -> &str {
        self.chain
            .iter()
            .zip(&self.set)
            .find_map(|(locale, set)| {
                set.iter()
                    .find_map(|(name, value)| (name == key).then_some(value.as_str()))
                    .or_else(|| shipped(locale, key))
            })
            .unwrap_or("")
    }

    pub fn list(&self, key: &str) -> Vec<String> {
        split_list(self.text(key))
            .unwrap_or_default()
            .into_iter()
            .map(Cow::into_owned)
            .collect()
    }

    /// One element of a list, empty when there is none.
    pub fn entry(&self, key: &str, index: i64) -> String {
        usize::try_from(index)
            .ok()
            .and_then(|index| self.list(key).into_iter().nth(index))
            .unwrap_or_default()
    }

    /// The Julian Day on which 8.5 and 8.6 change to the Gregorian calendar.
    pub fn change_date(&self) -> Option<i64> {
        self.text("GREGORIAN_CHANGE_DATE").parse().ok()
    }

    /// The name of the locale's era at `local` seconds and the year before its
    /// first, unless the time is before all of them.
    pub fn era(&self, local: i64) -> Option<(String, i64)> {
        let rows = self.list("LOCALE_ERAS");
        let rows: Vec<(i64, String, i64)> = rows
            .iter()
            .filter_map(|row| match split_list(row).ok()?.as_slice() {
                [start, name, before, ..] => {
                    Some((start.parse().ok()?, name.to_string(), before.parse().ok()?))
                }
                _ => None,
            })
            .collect();
        let (_, name, before) = rows.iter().rfind(|(start, ..)| *start <= local)?;
        Some((name.clone(), *before))
    }

    pub fn era_names(&self) -> Vec<String> {
        let rows = self.list("LOCALE_ERAS");
        rows.iter()
            .filter_map(|row| split_list(row).ok()?.get(1).map(ToString::to_string))
            .collect()
    }

    /// `format` with the groups that stand for other groups replaced.
    pub fn localize(&self, format: &str) -> String {
        self.replace(format, COMPOSITES.len())
    }

    /// Tcl's `string map` with the first `known` composites.
    fn replace(&self, format: &str, known: usize) -> String {
        let mut out = String::with_capacity(format.len());
        let mut rest = format;
        while let Some(at) = rest.find('%') {
            let (before, group) = rest.split_at(at);
            out.push_str(before);
            rest = &group[1..];
            if let Some(after) = rest.strip_prefix('%') {
                out.push_str("%%");
                rest = after;
                continue;
            }
            let found = COMPOSITES[..known]
                .iter()
                .enumerate()
                .find_map(|(i, (letters, to))| Some((i, to, rest.strip_prefix(letters)?)));
            let Some((i, to, after)) = found else {
                out.push('%');
                continue;
            };
            rest = after;
            match to {
                Ok(fixed) => out.push_str(fixed),
                Err(key) => out.push_str(&self.replace(self.text(key), i)),
            }
        }
        out.push_str(rest);
        out
    }
}

/// `msgcat::mcutil::getpreferences`: a locale and what it derives from.
fn preferences(name: &str) -> Vec<String> {
    let name = name.to_lowercase();
    let mut chain = vec![String::new()];
    let mut derived = String::new();
    for part in name.split('_') {
        if !derived.is_empty() {
            derived.push('_');
        }
        derived.push_str(part);
        if !derived.is_empty() && !derived.ends_with('_') {
            chain.push(derived.clone());
        }
    }
    chain.reverse();
    chain
}

/// Refuse a name that could load a file from elsewhere.
fn check_name(name: &str, release: TclVersion) -> Result<(), CmdError> {
    if release < TclVersion::V8_6 && name.contains('/') {
        return Err(CmdError::new(format!(
            "invalid newLocale value \"{name}\": could be path to unsafe code."
        )));
    }
    let drive = name.split_once(':').is_some_and(|(drive, _)| {
        !drive.is_empty() && drive.bytes().all(|b| b.is_ascii_alphabetic())
    });
    let climbs = name.split(['/', '\\']).any(|part| part.starts_with(".."));
    if release >= TclVersion::V9_0 && (name.starts_with(['/', '\\']) || drive || climbs) {
        return Err(CmdError::with_error_code(
            format!("locale \"{name}\" not valid"),
            tcl_syntax::list::join_list(["MSGCAT", "badLocale", name]),
        ));
    }
    Ok(())
}

/// `msgcat::mclocale`, or the locale `msgcat` starts with when it isn't loaded.
fn current<O, V>(ops: &mut O) -> String
where
    O: ValueOps<Value = V> + VarStore<Value = V>,
{
    if let Some(list) = VarStore::get(ops, GLOBAL_FRAME, "::msgcat::Loclist")
        && let Ok(names) = ops.list_elements(&list)
        && let Some(name) = names.first()
    {
        return ops.as_str(name).to_string();
    }
    ["LC_ALL", "LC_MESSAGES", "LANG"]
        .into_iter()
        .filter_map(|name| ops.get_elem(GLOBAL_FRAME, "::env", name))
        .collect::<Vec<_>>()
        .iter()
        .find_map(|value| locale_of_environment(&ops.as_str(value)))
        .unwrap_or_else(|| "c".to_owned())
}

/// `de_AT.UTF-8@euro` as the locale `de_AT_euro`.
fn locale_of_environment(value: &str) -> Option<String> {
    let (value, variant) = value.split_once('@').unwrap_or((value, ""));
    let (value, _codeset) = value.split_once('.').unwrap_or((value, ""));
    let (language, territory) = value.split_once('_').unwrap_or((value, ""));
    (!language.is_empty()).then(|| {
        [language, territory, variant]
            .into_iter()
            .filter(|part| !part.is_empty())
            .collect::<Vec<_>>()
            .join("_")
    })
}

fn member<O, V>(ops: &mut O, dict: &V, key: &str) -> Option<V>
where
    O: ValueOps<Value = V>,
{
    ops.dict_pairs(dict)
        .ok()?
        .into_iter()
        .find_map(|(name, value)| (&*ops.as_str(&name) == key).then_some(value))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn locale_derives_from_its_language_and_the_root() {
        assert_eq!(preferences("de_AT"), ["de_at", "de", ""]);
        assert_eq!(preferences(""), [""]);
        let catalog = Catalog::shipped("he_IL");
        assert_eq!(catalog.text("TIME_FORMAT"), "%H:%M:%S");
    }

    #[test]
    fn entry_outside_a_list_is_empty() {
        let root = Catalog::root();
        assert_eq!(root.entry("DAYS_OF_WEEK_FULL", 3), "Wednesday");
        assert_eq!(root.entry("DAYS_OF_WEEK_FULL", 7), "");
        assert_eq!(root.entry("DAYS_OF_WEEK_FULL", -1), "");
    }

    #[test]
    fn composite_groups_are_replaced_and_quoted_percents_are_not() {
        let root = Catalog::root();
        assert_eq!(root.localize("%D %%D %T"), "%m/%d/%Y %%D %H:%M:%S");
        assert_eq!(root.localize("é%R%"), "é%H:%M%");
    }

    #[test]
    fn era_is_the_last_that_began_and_none_before_the_first() {
        let eras = "{100 A 10} {200 {B c} 20}";
        let catalog = Catalog {
            chain: vec![String::new()],
            set: vec![vec![("LOCALE_ERAS".to_owned(), eras.to_owned())]],
        };
        assert_eq!(catalog.era(99), None);
        assert_eq!(catalog.era(199), Some(("A".to_owned(), 10)));
        assert_eq!(catalog.era(200), Some(("B c".to_owned(), 20)));
        assert_eq!(catalog.era_names(), ["A", "B c"]);
    }

    #[test]
    fn locale_that_could_name_a_file_elsewhere_is_refused() {
        for name in ["../x", "/x", "c:x", "a/../b"] {
            let error = check_name(name, TclVersion::V9_0).expect_err(name);
            assert_eq!(error.message(), format!("locale \"{name}\" not valid"));
        }
        assert!(check_name("de_at", TclVersion::V9_0).is_ok());
        assert!(check_name("a/b", TclVersion::V8_5).is_err());
    }

    #[test]
    fn environment_locale_loses_its_codeset() {
        let locale = |value| locale_of_environment(value);
        assert_eq!(locale("de_AT.UTF-8@euro").as_deref(), Some("de_AT_euro"));
        assert_eq!(locale("C").as_deref(), Some("C"));
        assert_eq!(locale(""), None);
    }

    #[test]
    fn earlier_releases_have_their_own_eras() {
        let names = |release| {
            let mut catalog = Catalog::shipped("ja");
            catalog.add_differences(release);
            catalog.era_names()
        };
        assert_eq!(
            names(TclVersion::V8_6).last().map(String::as_str),
            Some("令和")
        );
        assert_eq!(
            names(TclVersion::V8_5).last().map(String::as_str),
            Some("平成")
        );
        let mut hebrew = Catalog::shipped("he");
        hebrew.add_differences(TclVersion::V8_6);
        assert_eq!(hebrew.text("CE"), "לסה\"נ");
        hebrew.add_differences(TclVersion::V8_5);
        assert_eq!(hebrew.text("CE"), "לפסה\"נ");
    }

    #[test]
    fn hebrew_of_9_1_has_the_names_but_the_formats_and_eras_of_the_root() {
        let mut hebrew = Catalog::shipped("he_IL");
        hebrew.add_differences(TclVersion::V9_1);
        assert_eq!(hebrew.entry("MONTHS_FULL", 0), "ינואר");
        assert_eq!(hebrew.text("CE"), "C.E.");
        assert_eq!(hebrew.text("DATE_FORMAT"), "%m/%d/%Y");
    }

    #[test]
    fn every_shipped_list_can_be_read() {
        assert_eq!(SHIPPED.len(), 132);
        for locale in SHIPPED.keys() {
            let catalog = Catalog::shipped(locale);
            assert_eq!(catalog.list("DAYS_OF_WEEK_FULL").len(), 7, "{locale}");
            assert!(catalog.list("MONTHS_FULL").len() >= 12, "{locale}");
        }
        assert_eq!(Catalog::shipped("de_AT").entry("MONTHS_FULL", 0), "Jänner");
    }
}
