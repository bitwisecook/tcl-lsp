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

//! The files that a script names anywhere in its text, as a loop over names, a
//! helper procedure, `glob`, `eval` or a child interpreter can load them.
//!
//! A `source` with a path that the index can't follow says nothing about its
//! files, but the script still has to get their names from somewhere:
//!
//! ```tcl
//! foreach f {a b} {source [file join $here $f.tcl]}
//! testing {useLocal graph.tcl struct::graph}
//! ```

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::str::FromStr as _;
use std::sync::Arc;

use tower_lsp_server::ls_types::Uri;

/// The name of a file, as far as it is written.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
enum Written {
    Plain(String),
    /// `test_$name.tcl`: what stands before and after the computed part.
    Computed(String, String),
    Glob(String),
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
struct Name {
    /// The folder right in front of it: `snit` in `snit/snit.tcl`.
    folder: Option<String>,
    file: Written,
}

/// The files that one text names.
#[derive(Debug, Default)]
pub(crate) struct WrittenNames {
    names: BTreeSet<Name>,
    /// What each `package ifneeded` names.
    packages: Vec<(String, BTreeSet<Name>)>,
    /// The words of the text, if a computed name can consist of them.
    words: HashSet<String>,
    /// Where the text only asks for the version of a package, such as
    /// `[package provide Tcl]`.
    questions: BTreeSet<u32>,
    /// The variables that only ever hold written values, and whether those name
    /// scripts.
    values: BTreeMap<String, bool>,
}

impl WrittenNames {
    pub(crate) fn of(text: &str) -> Self {
        let questions = questions_in(text);
        let values = written_values(text);
        let text: String = (text.split_inclusive('\n'))
            .filter(|line| !line.trim_start().starts_with('#'))
            .collect();
        let mut names = BTreeSet::new();
        let mut packages = Vec::new();
        let mut rest = text.as_str();
        let declares = "package ifneeded ";
        while let Some((before, after)) = rest.split_once(declares) {
            names.extend(names_in(before));
            let until_next = &after[..after.find(declares).unwrap_or(after.len())];
            let (command, next) = after.split_at(end_of_command(until_next));
            match command.split_whitespace().next() {
                Some(package) => packages.push((package.to_owned(), names_in(command))),
                None => names.extend(names_in(command)),
            }
            rest = next;
        }
        names.extend(names_in(rest));
        let is_partly_written = names
            .iter()
            .any(|name| !matches!(name.file, Written::Plain(_)));
        let words = if is_partly_written {
            let ends = |c: char| c.is_whitespace() || "{}\"[]();$/".contains(c);
            let words = text.split(ends).filter(|word| !word.is_empty());
            words.map(str::to_owned).collect()
        } else {
            HashSet::new()
        };
        Self {
            names,
            packages,
            words,
            questions,
            values,
        }
    }
}

/// The last part of a written path, such as `$f.tcl` in `[file join $d $f.tcl]`
/// and in `[file dirname $d]/$f.tcl`.
fn last_part(path: &str) -> Option<&str> {
    let mut path = path.trim_matches('"');
    while let Some(inner) = path.strip_prefix("[file normalize ") {
        path = inner.strip_suffix(']')?;
    }
    let joined = (path.strip_prefix("[file join ")).and_then(|path| path.strip_suffix(']'));
    if let Some(parts) = joined.filter(|_| opening(path, '[', ']') == Some(0)) {
        return Some(&parts[start_of_part(parts, parts.len())..]);
    }
    let last = &path[start_of_part(path, path.len())..];
    let mut start = path.len() - last.len();
    while start > 0 {
        start = start_of_part(path, path[..start].strip_suffix('/')?.len());
    }
    Some(last)
}

/// The variables that the text never changes but with `set f $dir/pkg.tcl` or
/// `foreach f {a.tcl b.tcl}`, and whether all those values name a script.
fn written_values(text: &str) -> BTreeMap<String, bool> {
    let is_written = |part: &str| {
        !part.is_empty() && !part.contains('\\') && matches!(read_part(part), Written::Plain(_))
    };
    let mut values: BTreeMap<String, (usize, bool)> = BTreeMap::new();
    for (name, loops) in [("set ", false), ("foreach ", true), ("lmap ", true)] {
        for (at, _) in text.match_indices(name) {
            let before = text[..at].trim_end_matches([' ', '\t']);
            if !before.is_empty() && !before.ends_with(['\n', ';', '{', '[']) {
                continue;
            }
            let after = &text[at + name.len()..];
            let command = after[..end_of_command(after)].trim_end_matches([';', '\n']);
            let Some((variable, value)) = command.split_once(' ') else {
                continue;
            };
            let value = value.trim();
            let parts: Option<Vec<&str>> = if loops {
                let list = value
                    .strip_prefix('{')
                    .and_then(|list| list.split_once('}'));
                list.and_then(|(list, _)| list.split_whitespace().map(last_part).collect())
            } else {
                last_part(value).map(|part| vec![part])
            };
            let Some(parts) = parts.filter(|parts| parts.iter().all(|part| is_written(part)))
            else {
                continue;
            };
            let are_scripts = parts.iter().all(|part| !names_in(part).is_empty());
            let value = values.entry(variable.to_owned()).or_insert((0, true));
            *value = (value.0 + 1, value.1 && are_scripts);
        }
    }
    let is_changed_elsewhere = |variable: &str, changes: usize| {
        let places = tcl_lsp_core::rename_check::word_places(text, variable);
        let is_read = |at: usize| text[..at].ends_with(['$', '.']) || text[..at].ends_with("${");
        places.filter(|at| !is_read(*at)).count() != changes
    };
    values
        .into_iter()
        .filter(|(variable, (changes, _))| !is_changed_elsewhere(variable, *changes))
        .map(|(variable, (_, are_scripts))| (variable, are_scripts))
        .collect()
}

/// The places of `package provide` without a version.
fn questions_in(text: &str) -> BTreeSet<u32> {
    (text.match_indices("package provide "))
        .filter(|(at, command)| {
            let line = text[at + command.len()..].lines().next();
            let line = line.unwrap_or_default();
            let asks = line[..end_of_command(line)].trim_end_matches(';');
            asks.split_whitespace().count() == 1
        })
        .filter_map(|(at, _)| u32::try_from(at).ok())
        .collect()
}

/// Where the command that `text` starts in ends, or the script around it.
fn end_of_command(text: &str) -> usize {
    let end = tcl_lexer::command_boundaries(text)
        .first()
        .map_or(text.len(), |end| *end as usize);
    let mut depth = 0_usize;
    let mut is_quoted = false;
    let mut is_escaped = false;
    for (at, c) in text[..end].char_indices() {
        if std::mem::take(&mut is_escaped) {
            continue;
        }
        match c {
            '\\' => is_escaped = true,
            '"' if depth == 0 => is_quoted = !is_quoted,
            '{' | '[' => depth += 1,
            '}' | ']' if depth == 0 && !is_quoted => return at,
            '}' | ']' => depth = depth.saturating_sub(1),
            _ => {}
        }
    }
    end
}

/// The names of scripts in `text`. A package index is none: it loads nothing
/// before a `package require`.
fn names_in(text: &str) -> BTreeSet<Name> {
    let is_word = |c: char| c.is_alphanumeric() || c == '_';
    let mut names = BTreeSet::new();
    for (dot, _) in text.match_indices('.') {
        let rest = &text[dot + 1..];
        let extension = &rest[..rest.find(|c| !is_word(c)).unwrap_or(rest.len())];
        let end = dot + 1 + extension.len();
        let is_tcl = tcl_registry::dialects::TCL_SOURCE_EXTENSIONS
            .iter()
            .any(|known| known.eq_ignore_ascii_case(extension));
        if !is_tcl || text[end..].starts_with(['.', '-', '/']) {
            continue;
        }
        let start = start_of_part(text, dot);
        if start == dot || is_opened_to_write(&text[end..]) {
            continue;
        }
        let folder = before_the_part(&text[..start]).and_then(|before| {
            let folder = &before[start_of_part(before, before.len())..];
            let is_plain = !folder.is_empty() && !folder.starts_with('.');
            match read_part(folder) {
                Written::Plain(folder) if is_plain => Some(folder),
                _ => None,
            }
        });
        let file = read_part(&text[start..end]);
        if file == Written::Plain("pkgIndex.tcl".to_owned()) {
            continue;
        }
        names.insert(Name { folder, file });
    }
    names
}

/// Whether `rest` of an `open` has a mode that makes the file.
fn is_opened_to_write(rest: &str) -> bool {
    let mode = rest.trim_start_matches([']', '"', '}']).strip_prefix(' ');
    let mode = mode.and_then(|mode| mode.split([']', ' ', '\n']).next());
    mode.is_some_and(|mode| mode.len() <= 3 && mode.starts_with(['w', 'a']))
}

/// What stands in front of a part of a path, without the separator.
fn before_the_part(text: &str) -> Option<&str> {
    text.strip_suffix('/').or_else(|| {
        let command = &text[text.rfind('[')?..];
        (command.starts_with("[file join ") && text.ends_with(' ')).then(|| text.trim_end())
    })
}

/// Where the part of a path that ends at `end` begins.
fn start_of_part(text: &str, end: usize) -> usize {
    let mut start = end;
    while let Some(last) = text[..start].chars().next_back() {
        let opens = match last {
            '}' => text[..start].rfind("${"),
            ']' => opening(&text[..start], '[', ']'),
            ')' => opening(&text[..start], '(', ')'),
            c if c.is_whitespace() || "/\\\";{[(".contains(c) => None,
            _ => Some(start - last.len_utf8()),
        };
        let Some(opens) = opens else {
            break;
        };
        start = opens;
    }
    start
}

/// The bracket that belongs to the one at the end of `text`.
fn opening(text: &str, open: char, close: char) -> Option<usize> {
    let mut depth = 0_usize;
    for (at, c) in text.char_indices().rev() {
        if c == close {
            depth += 1;
        } else if c == open {
            depth -= 1;
            if depth == 0 {
                return Some(at);
            }
        }
    }
    None
}

fn read_part(part: &str) -> Written {
    let mut computed: Option<(usize, usize)> = None;
    let mut is_pattern = false;
    let mut at = 0;
    while let Some(c) = part[at..].chars().next() {
        let rest = &part[at..];
        let length = match c {
            '$' => {
                let name = |c: char| !(c.is_alphanumeric() || c == '_' || c == ':');
                let length = if rest.starts_with("${") {
                    rest.find('}').map_or(rest.len(), |end| end + 1)
                } else {
                    rest[1..].find(name).map_or(rest.len(), |end| end + 1)
                };
                let index = rest[length..].starts_with('(');
                let index = index.then(|| rest[length..].find(')')).flatten();
                Some(length + index.map_or(0, |end| end + 1))
            }
            '[' => {
                let length = (rest.char_indices())
                    .find(|(end, c)| *c == ']' && opening(&rest[..=*end], '[', ']') == Some(0))
                    .map_or(rest.len(), |(end, _)| end + 1);
                let inner = &rest[..length];
                if inner.contains(|c: char| c == '$' || c.is_whitespace()) {
                    Some(length)
                } else {
                    is_pattern = true;
                    None
                }
            }
            _ => {
                is_pattern |= matches!(c, '*' | '?');
                None
            }
        };
        if let Some(length) = length {
            let from = computed.map_or(at, |(from, _)| from);
            computed = Some((from, at + length));
        }
        at += length.unwrap_or(c.len_utf8());
    }
    match computed {
        Some((from, to)) => Written::Computed(part[..from].to_owned(), part[to..].to_owned()),
        None if is_pattern => Written::Glob(part.to_owned()),
        None => Written::Plain(part.to_owned()),
    }
}

/// The names of each document, with the hash of the text that they are from.
pub(crate) type KeptNames = HashMap<String, (u64, Arc<WrittenNames>)>;

/// A document with its folder.
type Place = (String, String);

/// The names of all indexed files.
struct Files(BTreeMap<String, Vec<Place>>);

impl Files {
    fn of<'a>(uris: impl Iterator<Item = &'a str>) -> Self {
        let mut files: BTreeMap<String, Vec<Place>> = BTreeMap::new();
        for uri in uris {
            if let Some((folder, name)) = folder_and_name(uri) {
                files
                    .entry(name)
                    .or_default()
                    .push((uri.to_owned(), folder));
            }
        }
        Self(files)
    }

    /// The files that `name` in a script of `folder` can mean: those near it,
    /// if there are any.
    fn named(&self, name: &Name, folder: &str, words: &HashSet<String>) -> Vec<&Place> {
        let here_or_in_a_named_folder = |place: &str| {
            let last = place.rsplit('/').next().unwrap_or_default();
            place == folder || is_below(place, folder) && words.contains(last)
        };
        let mut found: Vec<&Place> = match &name.file {
            Written::Plain(file) => self.0.get(file).into_iter().flatten().collect(),
            Written::Computed(before, after) => (self.0.iter())
                .filter(|(file, _)| {
                    let rest = file.strip_prefix(before.as_str());
                    let computed = rest.and_then(|rest| rest.strip_suffix(after.as_str()));
                    computed.is_some_and(|word| words.contains(word))
                })
                .flat_map(|(_, places)| places)
                .collect(),
            Written::Glob(pattern) => {
                return (self.0.iter())
                    .filter(|(file, _)| tcl_syntax::glob::string_match(pattern, file))
                    .flat_map(|(_, places)| places)
                    .filter(|(_, place)| here_or_in_a_named_folder(place))
                    .collect();
            }
        };
        let mut narrow = |is_meant: &dyn Fn(&str) -> bool| {
            if found.iter().any(|(_, place)| is_meant(place)) {
                found.retain(|(_, place)| is_meant(place));
            }
        };
        if let Some(last) = &name.folder {
            narrow(&|place| place.rsplit('/').next() == Some(last));
        }
        narrow(&|place| is_below(place, folder));
        narrow(&here_or_in_a_named_folder);
        found
    }
}

fn is_below(place: &str, folder: &str) -> bool {
    (place.strip_prefix(folder)).is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
}

fn folder_and_name(uri: &str) -> Option<(String, String)> {
    let path = Uri::from_str(uri).ok()?.to_file_path()?.into_owned();
    let path = path.to_string_lossy().replace('\\', "/");
    let (folder, name) = path.rsplit_once('/')?;
    Some((folder.to_owned(), name.to_owned()))
}

/// What the texts of a workspace say about the files that run together.
#[derive(Debug, Default)]
pub(crate) struct WrittenLoads {
    /// A file with one that it names.
    pub(crate) loads: Vec<(String, String)>,
    /// A package with the file that registers it and those that it loads.
    pub(crate) packages: Vec<(String, String, Vec<String>)>,
    /// Where a file only asks for the version of a package.
    pub(crate) questions: HashSet<(String, u32)>,
    /// A file with its variables that only ever hold written values.
    values: HashMap<String, BTreeMap<String, bool>>,
}

impl WrittenLoads {
    /// Whether `uri` writes every name that the computed `path` of one of its
    /// loads can end in.
    pub(crate) fn has_all_names_of(&self, uri: &str, path: &str) -> bool {
        let Some(part) = last_part(path) else {
            return false;
        };
        // `[localPath pkg.tcl]` has one name too.
        let is_one_name = |part: &str| !part.contains('$') && names_in(part).len() == 1;
        let (before, after) = match read_part(part) {
            Written::Computed(before, after) => (before, after),
            Written::Plain(name) => return !name.is_empty(),
            Written::Glob(_) => return false,
        };
        if is_one_name(part) {
            return true;
        }
        let variable = &part[before.len()..part.len() - after.len()];
        let variable = variable
            .trim_start_matches(['$', '{'])
            .trim_end_matches('}');
        let is_whole = before.is_empty() && after.is_empty();
        (self.values.get(uri).and_then(|values| values.get(variable)))
            .is_some_and(|are_scripts| *are_scripts || !is_whole && !names_in(part).is_empty())
    }

    /// What `names` say, where each belongs to a document.
    pub(crate) fn of(names: &KeptNames) -> Self {
        let files = Files::of(names.keys().map(String::as_str));
        let mut found = Self::default();
        for (uri, (_, written)) in names {
            let Some((folder, _)) = folder_and_name(uri) else {
                continue;
            };
            if !written.values.is_empty() {
                (found.values).insert(uri.clone(), written.values.clone());
            }
            let questions = written.questions.iter();
            (found.questions).extend(questions.map(|at| (uri.clone(), *at)));
            let all = |names: &BTreeSet<Name>| -> BTreeSet<String> {
                (names.iter())
                    .flat_map(|name| files.named(name, &folder, &written.words))
                    .map(|(file, _)| file.clone())
                    .filter(|file| file != uri)
                    .collect()
            };
            let loads = all(&written.names).into_iter();
            found.loads.extend(loads.map(|file| (uri.clone(), file)));
            for (package, names) in &written.packages {
                let files: Vec<String> = all(names).into_iter().collect();
                found.packages.push((package.clone(), uri.clone(), files));
            }
        }
        found
    }
}

/// Whether both files are in the folder of `loader`, or below it.
pub(crate) fn can_load_both(loader: &str, one: &str, other: &str) -> bool {
    let folder = |uri| folder_and_name(uri).map(|(folder, _)| folder);
    let Some(loader) = folder(loader) else {
        return false;
    };
    [one, other].iter().all(|uri| {
        let place = folder(uri);
        place.is_some_and(|place| is_below(&place, &loader))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The files that `text` in `/w/main.tcl` names.
    fn named(text: &str) -> String {
        let files = [
            "main.tcl",
            "a.tcl",
            "b.tcl",
            "test_a.tcl",
            "lib/c.tcl",
            "lib/a.tcl",
            "other/d.tcl",
        ];
        let texts = files.iter().map(|file| {
            let text = if *file == "main.tcl" { text } else { "" };
            (
                format!("file:///w/{file}"),
                (0, Arc::new(WrittenNames::of(text))),
            )
        });
        let mut found: Vec<String> = (WrittenLoads::of(&texts.collect()).loads.into_iter())
            .map(|(_, file)| file["file:///w/".len()..].to_owned())
            .collect();
        found.sort();
        found.join(" ")
    }

    #[test]
    fn a_script_names_the_files_that_it_loads() {
        for (text, files) in [
            (
                "foreach f {a b} {source [file join $here $f.tcl]}",
                "a.tcl b.tcl",
            ),
            ("foreach f {a.tcl b.tcl} {source $here/$f}", "a.tcl b.tcl"),
            ("proc one {n} {source $n.tcl}\none b", "b.tcl"),
            ("foreach {n} a {source test_${n}.tcl}", "test_a.tcl"),
            ("foreach n a {source [lindex $n 0].tcl}", "a.tcl"),
            ("source $x(a).tcl", "a.tcl"),
            (
                "foreach f [glob -directory $d {[ab].tcl}] {source $f}",
                "a.tcl b.tcl",
            ),
            (
                "foreach f [glob $d/*.tcl] {source $f}",
                "a.tcl b.tcl test_a.tcl",
            ),
            (
                "foreach f [glob [file join $d lib *.tcl]] {source $f}",
                "a.tcl b.tcl lib/a.tcl lib/c.tcl test_a.tcl",
            ),
            (
                "foreach f {a c} {source $d/lib/$f.tcl}",
                "lib/a.tcl lib/c.tcl",
            ),
            ("use [file join $d lib a.tcl]", "lib/a.tcl"),
            ("use lib/a.tcl", "lib/a.tcl"),
            ("use d.tcl", "other/d.tcl"),
            ("# foreach f {a b} {source $f.tcl}", ""),
            ("set out [open [file join $d a.tcl] w]", ""),
            ("set in [open $d/a.tcl r]", "a.tcl"),
            ("puts a.tclx; puts a.tcl.old; puts .tcl", ""),
            ("foreach f {x y} {source $f.tcl}", ""),
            (
                "if {$new} {package ifneeded one 1 {source c.tcl}}\nuse a.tcl",
                "a.tcl",
            ),
        ] {
            assert_eq!(named(text), files, "{text}");
        }
    }

    #[test]
    fn a_package_has_the_files_of_its_script() {
        let text = "package ifneeded one 1 [list source [file join $dir a.tcl]]\n\
                    package ifneeded two 1 \"source $dir/a.tcl\\nsource $dir/b.tcl\"\n\
                    set other [file join $dir pkgIndex.tcl]\n";
        let texts = HashMap::from([
            (
                "file:///w/pkgIndex.tcl".to_owned(),
                (0, Arc::new(WrittenNames::of(text))),
            ),
            ("file:///w/x/pkgIndex.tcl".to_owned(), (0, Arc::default())),
            ("file:///w/a.tcl".to_owned(), (0, Arc::default())),
            ("file:///w/b.tcl".to_owned(), (0, Arc::default())),
        ]);
        let found = WrittenLoads::of(&texts);
        assert!(found.loads.is_empty());
        let packages: Vec<(&str, usize)> = (found.packages.iter())
            .map(|(package, _, files)| (package.as_str(), files.len()))
            .collect();
        assert_eq!(packages, [("one", 1), ("two", 2)]);
    }

    #[test]
    fn a_question_for_a_version_provides_nothing() {
        for (command, asks) in [
            ("package provide Tk", true),
            ("package provide Tk; puts x", true),
            ("package provide Tk] 8.5]} return", true),
            ("package provide Tk}", true),
            ("package provide lib 1.0", false),
            ("package provide lib $v; puts x", false),
            ("package provide lib [version]", false),
            ("package provide lib \\\n    1.0", false),
        ] {
            let text = format!("# é\n{command}\n");
            let at = u32::try_from(text.find("package").unwrap()).unwrap();
            let expected = if asks { vec![at] } else { Vec::new() };
            assert_eq!(Vec::from_iter(questions_in(&text)), expected, "{command}");
        }
    }

    #[test]
    fn a_load_is_readable_if_all_its_names_are_written() {
        for (text, path, is_readable) in [
            ("set f [file join $dir pkg.tcl]\nsource $f", "$f", true),
            ("set f [file dirname $d]/pkg.tcl; source ${f}", "${f}", true),
            ("set f \"$dir/pkg.tcl\"\nsource $f", "$f", true),
            ("set f a.tcl\nsource $f\nset f b.tcl\nsource $f", "$f", true),
            ("foreach f {a.tcl b.tcl} {source $d/$f}", "$d/$f", true),
            (
                "foreach f {a b} {source [file join $d $f.tcl]}",
                "[file join $d $f.tcl]",
                true,
            ),
            ("lmap f {a b} {source $d/$f.tcl}", "$d/$f.tcl", true),
            ("foreach f {a b} {source $f}", "$f", false),
            ("foreach f {a b} {source $f.$end}", "$f.$end", false),
            ("foreach f [list pkg.tcl $other] {source $f}", "$f", false),
            ("foreach f {a.tcl} {source [pick $f]}", "[pick $f]", false),
            ("foreach f {a.tcl} {source $plugin}", "$plugin", false),
            ("set f a.tcl\nforeach f $files {source $f}", "$f", false),
            ("set f a.tcl\nset f $other\nsource $f", "$f", false),
            ("set f a.tcl\nproc load {f} {source $f}", "$f", false),
            ("set f [file join $d $name.tcl]\nsource $f", "$f", false),
            ("set f [pick a.tcl]\nsource $f", "$f", false),
            ("puts \"set f a.tcl\"\nsource $f", "$f", false),
            ("", "[file dirname [info script]]/pkg.tcl", true),
            ("", "[file normalize [file join $d pkg.tcl]]", true),
            ("", "[localPath pkg.tcl]", true),
            ("", "[pick pkg.tcl $other]", false),
            ("", "[lindex $argv 0]", false),
        ] {
            let mut found = WrittenLoads::default();
            (found.values).insert(String::new(), written_values(text));
            assert_eq!(found.has_all_names_of("", path), is_readable, "{text}");
        }
    }
}
