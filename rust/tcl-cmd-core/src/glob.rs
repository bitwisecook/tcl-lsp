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

//! `glob` over a host's filesystem capability, one implementation for both
//! runtimes (`Tcl_GlobObjCmd`, `TclGlob` and `DoGlob` in `tclFileName.c`,
//! `TclpMatchInDirectory` in `tclUnixFile.c`), with each release's errors and
//! its reading of `~` and repeated separators.

use tcl_dialect::TclVersion;
use tcl_platform::{Access, Env, Filesystem, FinderFiles, Host, HostError, Metadata};

use crate::error::CmdError;
use crate::files::finder::{FinderInfo, os_type};
use crate::files::{attribute, posix_error, type_name};
use crate::path::{PathReading, home_directory, translate};
use crate::prefix::OptionTable;

const OPTIONS: OptionTable<'static> = OptionTable::abbreviating(
    "option",
    &[
        "-directory",
        "-join",
        "-nocomplain",
        "-path",
        "-tails",
        "-types",
        "--",
    ],
);

/// `-types`: any of the kinds, and all of the permissions.
#[derive(Debug, Default)]
struct Types {
    kinds: Vec<&'static str>,
    access: Vec<Access>,
    readonly: bool,
    hidden: bool,
    /// A type and a creator of classic Mac OS, which only macOS tests.
    mac_type: Option<String>,
    mac_creator: Option<String>,
}

impl Types {
    /// The types in `list`, or none where it is empty. C reads it from its
    /// end, so the last bad word is the one it names.
    fn parse(list: &str, release: TclVersion) -> Result<Option<Self>, CmdError> {
        let words =
            tcl_syntax::list::split_list(list).map_err(|error| CmdError::list(error, list))?;
        if words.is_empty() {
            return Ok(None);
        }
        let mut types = Self::default();
        for word in words.iter().rev() {
            let word: &str = word;
            match word {
                "readonly" => types.readonly = true,
                "hidden" => types.hidden = true,
                "r" => types.access.push(Access::Read),
                "w" => types.access.push(Access::Write),
                "x" => types.access.push(Access::Execute),
                "b" => types.kinds.push("blockSpecial"),
                "c" => types.kinds.push("characterSpecial"),
                "d" => types.kinds.push("directory"),
                "f" => types.kinds.push("file"),
                "l" => types.kinds.push("link"),
                "p" => types.kinds.push("fifo"),
                "s" => types.kinds.push("socket"),
                _ => {
                    let (seen, code) = match mac_code(word) {
                        Some((MacCode::Type, code)) => (&mut types.mac_type, code),
                        Some((MacCode::Creator, code)) => (&mut types.mac_creator, code),
                        None => {
                            return Err(CmdError::coded_from_8_6(
                                format!("bad argument to \"-types\": {word}"),
                                "TCL ARGUMENT BAD",
                                release,
                            ));
                        }
                    };
                    if seen.replace(code).is_some() {
                        return Err(CmdError::coded_from_8_6(
                            "only one MacOS type or creator argument to \"-types\" allowed",
                            "TCL ARGUMENT BAD",
                            release,
                        ));
                    }
                }
            }
        }
        Ok(Some(types))
    }
}

enum MacCode {
    Type,
    Creator,
}

fn mac_code(word: &str) -> Option<(MacCode, String)> {
    if word.len() == 4 {
        return Some((MacCode::Type, word.to_owned()));
    }
    let words = tcl_syntax::list::split_list(word).ok()?;
    match words.as_slice() {
        [system, kind, code] if *system == "macintosh" => match &**kind {
            "type" => Some((MacCode::Type, code.to_string())),
            "creator" => Some((MacCode::Creator, code.to_string())),
            _ => None,
        },
        _ => None,
    }
}

/// The words of a `glob` command, read.
#[derive(Default)]
struct Request {
    /// What `-directory` or `-path` names, taken literally.
    prefix: Option<String>,
    /// The quoted end of a `-path` that names no directory: each pattern
    /// starts with it.
    stem: Option<String>,
    join: bool,
    complain: bool,
    tails: bool,
    types: Option<String>,
}

impl Request {
    /// The options, and how many words they take.
    fn parse<W: AsRef<str>>(words: &[W], release: TclVersion) -> Result<(Self, usize), CmdError> {
        let mut request = Self {
            complain: release < TclVersion::V9_0,
            ..Self::default()
        };
        let mut path = false;
        let mut at = 0;
        while let Some(word) = words.get(at).map(AsRef::as_ref) {
            // Only a word that starts with `-` can be a wrong option.
            if !word.starts_with('-') {
                break;
            }
            let option = OPTIONS.names()[OPTIONS.index_of_in(word.as_bytes(), release)?];
            at += 1;
            let value = || {
                words.get(at).map(AsRef::as_ref).ok_or_else(|| {
                    CmdError::coded_from_8_6(
                        format!("missing argument to \"{option}\""),
                        "TCL ARGUMENT MISSING",
                        release,
                    )
                })
            };
            match option {
                "-directory" | "-path" => {
                    let value = value()?;
                    if request.prefix.is_some() {
                        return Err(second_root(option, path, release));
                    }
                    path = option == "-path";
                    request.prefix = Some(value.to_owned());
                    at += 1;
                }
                "-types" => {
                    let value = value()?;
                    tcl_syntax::list::split_list(value)
                        .map_err(|error| CmdError::list(error, value))?;
                    request.types = Some(value.to_owned());
                    at += 1;
                }
                "-join" => request.join = true,
                "-nocomplain" => request.complain = false,
                "-tails" => request.tails = true,
                _ => break,
            }
        }
        if at == words.len() && release < TclVersion::V8_6 {
            return Err(CmdError::wrong_args("glob ?switches? name ?name ...?"));
        }
        if request.tails && request.prefix.is_none() {
            return Err(CmdError::coded_from_8_6(
                "\"-tails\" must be used with either \"-directory\" or \"-path\"",
                "TCL OPERATION GLOB BADOPTIONCOMBINATION",
                release,
            ));
        }
        if path {
            request.split_path(release);
        }
        Ok((request, at))
    }

    /// Split what `-path` names into the directory to look in and the start
    /// of the names to look for.
    fn split_path(&mut self, release: TclVersion) {
        let path = self.prefix.take().unwrap_or_default();
        let windows = reads_windows(release);
        let last = path
            .rfind(|c| c == '/' || (windows && matches!(c, '\\' | ':')))
            .map_or(0, |at| at + 1);
        if last == path.len() {
            self.prefix = Some(path);
            return;
        }
        if last > 0 {
            self.prefix = Some(match &path[..last - 1] {
                directory if directory.contains(['/', '\\']) => directory.to_owned(),
                _ => path[..last].to_owned(),
            });
        } else if release >= TclVersion::V8_5 {
            self.tails = false;
        }
        let mut stem = String::new();
        for c in path[last..].chars() {
            if matches!(c, '\\' | '[' | ']' | '*' | '?' | '{' | '}') {
                stem.push('\\');
            }
            stem.push(c);
        }
        self.stem = Some(stem);
    }
}

/// `-directory` or `-path` where one of them was given already.
fn second_root(option: &str, path_given: bool, release: TclVersion) -> CmdError {
    let path = option == "-path";
    let message = if release < TclVersion::V8_6 {
        let other = if path { "-directory" } else { "-path" };
        format!("\"{option}\" cannot be used with \"{other}\"")
    } else if path == path_given {
        format!("\"{option}\" may only be used once")
    } else if path {
        // As C words it.
        "\"-path\" cannot be used with \"-dictionary\"".to_owned()
    } else {
        "\"-directory\" cannot be used with \"-path\"".to_owned()
    };
    CmdError::coded_from_8_6(message, "TCL OPERATION GLOB BADOPTIONCOMBINATION", release)
}

/// `glob ?option ...? ?pattern ...?`, given the words after `glob`: the names
/// in the order of the patterns, and for each pattern in the order the host
/// lists them.
///
/// # Errors
/// The release's option and pattern errors, a directory that cannot be read,
/// and before 9.0 no match, unless `-nocomplain` is given.
pub fn glob<W: AsRef<str>>(
    host: &dyn Host,
    words: &[W],
    release: TclVersion,
) -> Result<Vec<String>, CmdError> {
    let (request, options) = Request::parse(words, release)?;
    let types = match &request.types {
        Some(list) => Types::parse(list, release)?,
        None => None,
    };
    let words = &words[options..];
    let stem = request.stem.as_deref().unwrap_or_default();
    let patterns: Vec<String> = if request.join {
        let words: Vec<&str> = words.iter().map(AsRef::as_ref).collect();
        vec![format!("{stem}{}", words.join("/"))]
    } else {
        words
            .iter()
            .map(|word| format!("{stem}{}", word.as_ref()))
            .collect()
    };
    let mut names = Vec::new();
    let windows = reads_windows(release);
    if let Some(fs) = host.filesystem() {
        let search = Search {
            fs,
            env: host.env(),
            release,
            types: types.as_ref(),
            nocase: windows || release >= TclVersion::V9_1 && fs.macos_glob_nocase(),
            windows,
        };
        for pattern in &patterns {
            match search.pattern(pattern, &request) {
                Ok(found) => names.extend(found),
                // 8.4 keeps quiet about any error in a pattern.
                Err(_) if release < TclVersion::V8_5 && !request.complain => {}
                Err(error) => return Err(error),
            }
        }
    }
    if names.is_empty() && request.complain {
        let plural = if request.join || words.len() == 1 {
            ""
        } else {
            "s"
        };
        let given = if request.join {
            patterns.concat()
        } else {
            let words: Vec<&str> = words.iter().map(AsRef::as_ref).collect();
            words.join(" ")
        };
        return Err(CmdError::coded_from_8_6(
            format!("no files matched glob pattern{plural} \"{given}\""),
            "TCL OPERATION GLOB NOMATCH",
            release,
        ));
    }
    Ok(names)
}

const fn reads_windows(release: TclVersion) -> bool {
    matches!(PathReading::of_release(release), PathReading::Windows(_))
}

/// Whether the last element of `path` starts with a dot.
fn is_dotted(path: &str) -> bool {
    path.rsplit('/')
        .next()
        .is_some_and(|name| name.starts_with('.'))
}

/// `name` in `directory`.
fn child(directory: &str, name: &str) -> String {
    let separator = if directory.is_empty() || directory.ends_with('/') {
        ""
    } else {
        "/"
    };
    format!("{directory}{separator}{name}")
}

/// `SkipToChar`: where the unquoted `wanted` is in `text` outside any braces.
fn position_outside_braces(text: &str, wanted: u8) -> Option<usize> {
    let (mut quoted, mut level) = (false, 0_i32);
    for (at, byte) in text.bytes().enumerate() {
        if quoted {
            quoted = false;
        } else if level == 0 && byte == wanted {
            return Some(at);
        } else {
            match byte {
                b'{' => level += 1,
                b'}' => level -= 1,
                b'\\' => quoted = true,
                _ => {}
            }
        }
    }
    None
}

/// Where a pattern's first element ends.
enum Element {
    /// At its end or at a separator, which a `\` may quote.
    Plain(usize),
    /// Not before the pair of braces with these positions.
    Braces(usize, usize),
}

struct Search<'h> {
    fs: &'h dyn Filesystem,
    env: &'h dyn Env,
    release: TclVersion,
    types: Option<&'h Types>,
    nocase: bool,
    windows: bool,
}

impl Search<'_> {
    /// `TclGlob`: the names one pattern matches.
    fn pattern(&self, pattern: &str, request: &Request) -> Result<Vec<String>, CmdError> {
        let mut found = Vec::new();
        if self.release < TclVersion::V8_5 {
            let (mut head, mut rest) = if let Some(prefix) = &request.prefix {
                (self.expand_home(prefix)?.concat(), pattern)
            } else {
                let [home, rest] = self.expand_home(pattern)?;
                (home, &pattern[pattern.len() - rest.len()..])
            };
            let mut skip = head.len();
            if !head.is_empty() && !self.ends_element(&head) {
                if request.prefix.is_some() && request.stem.is_none() {
                    head.push('/');
                    rest = rest.strip_prefix('/').unwrap_or(rest);
                }
                skip += 1;
            }
            self.descend(&mut found, Some(&head), rest, true)?;
            if request.tails {
                self.strip(&mut found, skip, pattern);
            }
            return Ok(found);
        }
        let mut rest = pattern;
        let mut prefix = request.prefix.clone();
        // C's `TCL_GLOBMODE_DIR`.
        let mut directory = request.stem.is_none();
        if prefix.is_none() && self.release < TclVersion::V9_0 && pattern.starts_with('~') {
            let [home, after] = self.expand_home(pattern)?;
            rest = &pattern[pattern.len() - after.len()..];
            rest = rest.strip_prefix(['/', '\\', ':']).unwrap_or(rest);
            prefix = Some(home);
        }
        if self.windows && prefix.is_none() {
            directory = false;
            (prefix, rest) = self.windows_prefix(rest);
        } else if prefix.is_none()
            && rest.starts_with('/')
            && (self.release < TclVersion::V9_0 || !rest.starts_with("//"))
        {
            prefix = Some("/".to_owned());
            rest = &rest[1..];
        }
        match &prefix {
            Some(prefix) if rest.is_empty() => {
                let exists = self
                    .native(prefix)
                    .is_ok_and(|native| self.fs.exists(&native));
                if self.types.is_some() {
                    self.keep(&mut found, prefix.clone())?;
                } else if exists {
                    found.push(prefix.clone());
                }
            }
            _ => self.descend(&mut found, prefix.as_deref(), rest, directory)?,
        }
        if request.tails
            && let Some(prefix) = &prefix
        {
            let separator = usize::from(!prefix.is_empty() && !self.ends_element(prefix));
            self.strip(&mut found, prefix.len() + separator, pattern);
        }
        Ok(found)
    }

    /// Whether `c` ends an element of a pattern. To 8.4 on Windows a `:` does,
    /// and to later releases only in the prefix.
    fn separates(&self, c: u8) -> bool {
        c == b'/' || self.windows && (c == b'\\' || c == b':' && self.release < TclVersion::V8_5)
    }

    /// Whether another name can follow `directory` at once.
    fn ends_element(&self, directory: &str) -> bool {
        directory.ends_with('/') || self.windows && directory.ends_with(['\\', ':'])
    }

    /// An entry that the host listed for `directory`.
    fn entry(&self, directory: &str, name: &str) -> String {
        // 8.5 and 8.6 add a `/` after a `\`.
        let doubles = (TclVersion::V8_5..TclVersion::V9_0).contains(&self.release);
        if self.ends_element(directory) && !(doubles && directory.ends_with('\\')) {
            format!("{directory}{name}")
        } else {
            child(directory, name)
        }
    }

    /// The prefix `TclGlob` takes off a pattern on Windows, where it is given
    /// none: a drive with its separators, the share, or for a `/` the root of
    /// the current drive.
    fn windows_prefix<'p>(&self, pattern: &'p str) -> (Option<String>, &'p str) {
        let bytes = pattern.as_bytes();
        if let [letter, b':', ..] = bytes
            && letter.is_ascii()
        {
            let mut prefix = pattern[..1].to_owned();
            let mut at = 1;
            loop {
                match bytes[at..] {
                    [b'\\', next @ (b'/' | b'\\' | b':'), ..] => {
                        prefix.push(if next == b'\\' { '/' } else { char::from(next) });
                        at += 2;
                    }
                    [next @ (b'/' | b':'), ..] => {
                        prefix.push(char::from(next));
                        at += 1;
                    }
                    _ => return (Some(prefix), &pattern[at..]),
                }
            }
        }
        if !matches!(bytes, [b'/', ..] | [b'\\', b'\\', ..]) {
            return (None, pattern);
        }
        let (root, rest) = crate::path::windows_root(pattern, self.release);
        if root != "/" {
            return (Some(root), rest);
        }
        let cwd = self.env.cwd().unwrap_or_default();
        let drive = cwd.get(..3).unwrap_or("/").to_owned();
        (
            Some(drive),
            &pattern[if bytes[0] == b'/' { 1 } else { 2 }..],
        )
    }

    /// `-tails`: drop the first `skip` bytes, those of the directory.
    fn strip(&self, names: &mut [String], skip: usize, pattern: &str) {
        for name in names {
            *name = if name.len() == skip {
                let rooted = pattern.bytes().next().is_some_and(|c| self.separates(c));
                if rooted { "/" } else { "." }.to_owned()
            } else {
                name.get(skip..).unwrap_or_default().to_owned()
            };
        }
    }

    /// `DoTildeSubst` on the first element of `name`: the home directory it
    /// names, if it does, and the rest.
    fn expand_home(&self, name: &str) -> Result<[String; 2], CmdError> {
        let Some(user) = name.strip_prefix('~') else {
            return Ok([String::new(), name.to_owned()]);
        };
        let ends = |c: u8| c == b'/' || self.windows && matches!(c, b'\\' | b':');
        let bytes = user.as_bytes();
        let end = (0..user.len())
            .find(|&at| match bytes[at] {
                b'\\' => bytes.get(at + 1).is_some_and(|&next| ends(next)),
                c => ends(c),
            })
            .unwrap_or(user.len());
        let user_name = &user[..end];
        let home =
            home_directory(self.env, user_name.as_bytes(), self.release).map_err(|error| {
                let code = if user_name.is_empty() {
                    "TCL FILENAME NO_HOME".to_owned()
                } else {
                    tcl_syntax::list::join_list(["TCL", "LOOKUP", "USER", user_name])
                };
                CmdError::coded_from_8_6(error.into_message(), &code, self.release)
            })?;
        Ok([
            String::from_utf8_lossy(&home).into_owned(),
            user[end..].to_owned(),
        ])
    }

    fn native(&self, name: &str) -> Result<String, CmdError> {
        translate(name.as_bytes(), self.release, self.env)
            .map(|native| String::from_utf8_lossy(&native).into_owned())
    }

    /// A literal `element` after `head`, `last` in its pattern or not.
    fn child_on_windows(
        &self,
        head: &str,
        element: &str,
        is_directory: bool,
        last: bool,
    ) -> String {
        let volume =
            self.ends_element(head) && (self.release >= TclVersion::V9_0 || !head.ends_with('\\'));
        let adjoins = if is_directory {
            volume && !element.is_empty()
        } else {
            head.ends_with(['/', '\\']) || element.is_empty() || !last && volume
        };
        format!("{head}{}{element}", if adjoins { "" } else { "/" })
    }

    /// `DoGlob`: what `pattern` matches in `directory`, or in the working
    /// directory. To Windows a prefix that is no whole directory joins
    /// otherwise, hence `is_directory`.
    fn descend(
        &self,
        found: &mut Vec<String>,
        directory: Option<&str>,
        pattern: &str,
        is_directory: bool,
    ) -> Result<(), CmdError> {
        let mut start = 0;
        let mut separators = String::new();
        loop {
            match pattern.as_bytes()[start..] {
                [b'\\', next, ..] if self.separates(next) => {
                    start += 2;
                    separators.push(if next == b'\\' { '/' } else { char::from(next) });
                }
                [next, ..] if next != b'\\' && self.separates(next) => {
                    start += 1;
                    separators.push(char::from(next));
                }
                _ => break,
            }
        }
        let rooted = !separators.is_empty();
        // 8.4 keeps each separator it was given.
        let as_written = self.release < TclVersion::V8_5;
        let mut head = directory.map(str::to_owned);
        if as_written && let Some(head) = &mut head {
            head.push_str(&separators);
        }
        let pattern = &pattern[start..];
        let end = match self.element(pattern)? {
            Element::Plain(end) => end,
            Element::Braces(open, close) => {
                let mut inside = &pattern[open + 1..close];
                loop {
                    let comma = position_outside_braces(inside, b',');
                    let one = &inside[..comma.unwrap_or(inside.len())];
                    let chosen = format!("{}{one}{}", &pattern[..open], &pattern[close + 1..]);
                    self.descend(found, head.as_deref(), &chosen, is_directory)?;
                    match comma {
                        Some(comma) => inside = &inside[comma + 1..],
                        None => return Ok(()),
                    }
                }
            }
        };
        let (element, rest) = pattern.split_at(end);
        if element.contains(['*', '[', ']', '?', '\\']) {
            if rest.is_empty() {
                return self.list(found, head.as_deref(), element, self.types);
            }
            let only_directories = Types {
                kinds: vec!["directory"],
                ..Types::default()
            };
            let mut directories = Vec::new();
            self.list(
                &mut directories,
                head.as_deref(),
                element,
                Some(&only_directories),
            )?;
            for mut directory in directories {
                // A name that starts with `~` here is no home directory.
                let guarded = self.release < TclVersion::V9_0
                    && head.as_deref().is_none_or(str::is_empty)
                    && directory.starts_with('~');
                let before = found.len();
                if guarded {
                    directory.insert_str(0, "./");
                }
                if as_written {
                    directory.push('/');
                }
                self.descend(found, Some(&directory), &rest[1..], true)?;
                if guarded {
                    for name in &mut found[before..] {
                        name.drain(..2);
                    }
                }
            }
            return Ok(());
        }
        let joined = match &head {
            Some(head) if as_written => format!("{head}{element}"),
            Some(head) if self.windows => {
                self.child_on_windows(head, element, is_directory, rest.is_empty())
            }
            Some(head) => child(head, element),
            None => element.to_owned(),
        };
        if !rest.is_empty() {
            return self.descend(found, Some(&joined), rest, true);
        }
        self.keep(
            found,
            match joined.as_str() {
                "" if rooted => "/".to_owned(),
                "" => ".".to_owned(),
                _ if as_written && self.windows => joined.replace('\\', "/"),
                _ => joined,
            },
        )
    }

    /// Find the end of the first element of `pattern`, or its first pair of
    /// braces.
    fn element(&self, pattern: &str) -> Result<Element, CmdError> {
        let unmatched = |which: &str| {
            CmdError::coded_from_8_6(
                format!("unmatched {which}-brace in file name"),
                "TCL OPERATION GLOB BALANCE",
                self.release,
            )
        };
        let mut bytes = pattern.bytes().enumerate();
        while let Some((at, byte)) = bytes.next() {
            match byte {
                b'\\' => {
                    if bytes.next().is_some_and(|(_, next)| self.separates(next)) {
                        return Ok(Element::Plain(at));
                    }
                }
                _ if self.separates(byte) => return Ok(Element::Plain(at)),
                b'{' => {
                    return position_outside_braces(&pattern[at + 1..], b'}')
                        .map(|close| Element::Braces(at, at + 1 + close))
                        .ok_or_else(|| unmatched("open"));
                }
                b'}' => return Err(unmatched("close")),
                _ => {}
            }
        }
        Ok(Element::Plain(pattern.len()))
    }

    /// `TclpMatchInDirectory` with a pattern: the entries of `directory`
    /// that match it and are of `types`.
    fn list(
        &self,
        found: &mut Vec<String>,
        directory: Option<&str>,
        pattern: &str,
        types: Option<&Types>,
    ) -> Result<(), CmdError> {
        let named = directory.unwrap_or_default();
        let native = match named {
            "" => ".".to_owned(),
            _ => self.native(named)?,
        };
        if !self.fs.metadata(&native).is_ok_and(|meta| meta.is_dir) {
            return Ok(());
        }
        let entries = self
            .fs
            .read_dir(&native)
            .map_err(|error| self.unreadable(named, &native, &error))?;
        let dotted = pattern.starts_with('.') || pattern.starts_with("\\.");
        let hidden = dotted || types.is_some_and(|types| types.hidden);
        let own = [".", ".."].map(str::to_owned);
        for name in own.into_iter().chain(entries) {
            // On Windows only an attribute hides a file.
            // macOS has a flag as well.
            let listed = name.starts_with('.') == hidden
                || hidden && !dotted && self.finder().is_some()
                || self.windows && !matches!(name.as_str(), "." | "..");
            if listed
                && tcl_syntax::glob::string_case_match(pattern, &name, self.nocase)
                && self.is_listed(&self.entry(&native, &name), types)?
            {
                found.push(self.entry(named, &name));
            }
        }
        Ok(())
    }

    fn unreadable(&self, named: &str, native: &str, error: &HostError) -> CmdError {
        let directory = match named {
            "" => self.env.cwd().unwrap_or_default(),
            _ => native.to_owned(),
        };
        let (errno, reason) = posix_error(error, self.release);
        let message = format!(
            "couldn't read directory \"{}\": {reason}",
            child(&directory, "")
        );
        match errno {
            Some(errno) => CmdError::with_error_code(
                message,
                tcl_syntax::list::join_list(["POSIX", errno, &reason]),
            ),
            None => CmdError::new(message),
        }
    }

    /// `TclpMatchInDirectory` without a pattern: `name` itself, if it is
    /// there and of the types asked for.
    fn keep(&self, found: &mut Vec<String>, name: String) -> Result<(), CmdError> {
        let native = self.native(&name)?;
        if self.is_listed(&native, self.types)?
            && (self.types.is_some() || self.fs.symlink_metadata(&native).is_ok())
        {
            found.push(name);
        }
        Ok(())
    }

    fn is_listed(&self, native: &str, types: Option<&Types>) -> Result<bool, CmdError> {
        if self.windows {
            return Ok(self.is_of_on_windows(native, types));
        }
        let Some(types) = types else {
            return Ok(true);
        };
        Ok(self.is_of(native, types)
            && match self.finder() {
                Some(finder) => self.is_of_on_macos(finder, native, types)?,
                None => true,
            })
    }

    /// The Finder's view of the files, which 8.4 doesn't know.
    fn finder(&self) -> Option<&dyn FinderFiles> {
        self.fs
            .finder()
            .filter(|_| self.release >= TclVersion::V8_5)
    }

    /// `TclMacOSXMatchType`.
    fn is_of_on_macos(
        &self,
        finder: &dyn FinderFiles,
        native: &str,
        types: &Types,
    ) -> Result<bool, CmdError> {
        let codes = [&types.mac_type, &types.mac_creator];
        if !types.hidden && codes.iter().all(|code| code.is_none()) {
            return Ok(true);
        }
        let Ok(meta) = self.fs.metadata(native) else {
            return Ok(false);
        };
        let Ok(info) = FinderInfo::read(finder, native) else {
            return Ok(false);
        };
        if types.hidden && !info.is_invisible() && !is_dotted(native) {
            return Ok(false);
        }
        for (code, present) in codes.into_iter().zip([info.kind(), info.creator()]) {
            if let Some(code) = code
                && (meta.is_dir || os_type(code, self.release)? != present)
            {
                return Ok(false);
            }
        }
        Ok(true)
    }

    /// `NativeMatchType` of `tclWinFile.c`, which goes by the attributes.
    fn is_of_on_windows(&self, native: &str, types: Option<&Types>) -> bool {
        let Ok(bits) = self.fs.attribute_bits(native) else {
            // A directory can list a name that only `\\?\` reaches.
            return types.is_none();
        };
        // Some releases of Windows call the root of a drive hidden.
        let drive = native.strip_suffix(['/', '\\']).unwrap_or(native);
        let root = drive.is_empty() || drive.len() == 2 && drive.ends_with(':');
        let hidden = bits & attribute::HIDDEN != 0 && !root;
        let Some(types) = types else {
            return !hidden;
        };
        let read_only = bits & attribute::READONLY != 0;
        let is_directory = bits & attribute::DIRECTORY != 0;
        hidden == types.hidden
            && (read_only || !types.readonly)
            && types.access.iter().all(|&access| match access {
                Access::Read => true,
                Access::Write => !read_only,
                Access::Execute => is_directory || self.fs.accessible(native, access),
            })
            && (types.kinds.is_empty()
                || types.kinds.iter().any(|&kind| match kind {
                    "directory" => is_directory,
                    "file" => !is_directory,
                    "link" => bits & attribute::REPARSE_POINT != 0,
                    _ => false,
                }))
    }

    /// `NativeMatchType`: links are followed, but a link is one of kind `l`
    /// too.
    fn is_of(&self, native: &str, types: &Types) -> bool {
        let meta = self.fs.metadata(native);
        if types.readonly || types.hidden || !types.access.is_empty() {
            let Ok(meta) = &meta else { return false };
            if types.readonly && self.is_writable(native, meta)
                || types.hidden && self.finder().is_none() && !is_dotted(native)
                || !types
                    .access
                    .iter()
                    .all(|&access| self.fs.accessible(native, access))
            {
                return false;
            }
        }
        types.kinds.is_empty()
            || meta.is_ok_and(|meta| types.kinds.contains(&type_name(&meta)))
            || types.kinds.contains(&"link")
                && self
                    .fs
                    .symlink_metadata(native)
                    .is_ok_and(|meta| meta.is_symlink)
    }

    /// Whether anyone may write the file, or on a host without modes the
    /// interpreter.
    fn is_writable(&self, native: &str, meta: &Metadata) -> bool {
        if self
            .finder()
            .is_some_and(|finder| finder.is_immutable(native).unwrap_or(false))
        {
            false
        } else if meta.mode == 0 {
            self.fs.accessible(native, Access::Write)
        } else {
            meta.mode & 0o222 != 0
        }
    }
}
