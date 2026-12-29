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

//! Making a bundle safe to post and stable to compare.
//!
//! Every string outside the recorded source is rewritten so the workspace
//! root becomes a relative path, the home directory becomes `~`, and a file
//! URI outside both is named by the number of its directory. That is
//! what keeps a user's directory layout out of a public issue, and it is also
//! what lets a replay in a temporary directory produce the same bundle.
//! Values under a key that names a credential are dropped outright.

use std::collections::HashMap;
use std::path::Path;
use std::str::FromStr;

use tower_lsp_server::ls_types::Uri;

use serde_json::{Map, Value};
use tcl_lsp_core::vfs::SourceStore;

/// Object keys whose values are source text, recorded verbatim.
const VERBATIM_KEYS: &[&str] = &["text", "written"];

/// Endings that mark a key as a credential, matched case-insensitively:
/// `apiToken` and `clientSecret` are credentials, `semanticTokens` is not.
const SECRET_KEY_ENDINGS: &[&str] = &[
    "token",
    "secret",
    "password",
    "passwd",
    "apikey",
    "api_key",
    "credential",
    "credentials",
    "privatekey",
    "private_key",
];

/// What the name of a file outside the workspace and home starts with.
const EXTERNAL: &str = "[external]/";

/// The replacement for a credential's value.
pub(super) const REDACTED: &str = "[redacted]";

/// The sections whose external directories are numbered first. A replay
/// reproduces them, and [`super::replay_view`] ignores others, such as
/// `index`, whose URIs would otherwise shift the numbers.
const NUMBERED_FIRST: &[&str] = &["loadTree", "outputs"];

/// Rewrites absolute paths and URIs to their workspace-relative form.
pub(super) struct Redactor<'a> {
    /// `(prefix, replacement)`, longest prefix first.
    rules: Vec<(String, String)>,
    /// Resolves the links in a directory, so two spellings share a number.
    store: &'a dyn SourceStore,
    /// The number of each external directory, in the order the report names
    /// them. A hash would be the same in every report and could be guessed.
    external: HashMap<String, usize>,
}

impl<'a> Redactor<'a> {
    /// A redactor for a workspace at `root`, run by a user whose home is
    /// `home`. Both are spelt as a `file:` URI and as a path, so a URI in a
    /// location and a path in a hover both lose the prefix.
    pub(super) fn new(root: &Path, home: Option<&Path>, store: &'a dyn SourceStore) -> Self {
        let mut rules: Vec<(String, String)> = Vec::new();
        let mut add = |dir: &Path, short: &str| {
            let path = dir.to_string_lossy().trim_end_matches('/').to_owned();
            if path.is_empty() {
                return;
            }
            if let Some(uri) = crate::canonical_file_uri(dir) {
                let uri = uri.as_str().trim_end_matches('/').to_owned();
                rules.push((format!("{uri}/"), with_slash(short)));
                rules.push((uri, short.to_owned()));
            }
            rules.push((format!("{path}/"), with_slash(short)));
            rules.push((path, short.to_owned()));
        };
        add(root, "");
        if let Some(home) = home {
            add(home, "~");
        }
        // Longest first, so the workspace (usually under home) wins over home,
        // and a URI wins over the bare path it contains.
        rules.sort_by(|a, b| b.0.len().cmp(&a.0.len()).then_with(|| a.0.cmp(&b.0)));
        Self {
            rules,
            store,
            external: HashMap::new(),
        }
    }

    /// Rewrite one string.
    pub(super) fn string(&mut self, text: &str) -> String {
        if let Some((prefix, short)) = self.rules.iter().find(|(prefix, _)| text == prefix) {
            debug_assert_eq!(text, prefix);
            return if short.is_empty() {
                ".".to_owned()
            } else {
                short.clone()
            };
        }
        let mut out = text.to_owned();
        for (prefix, short) in &self.rules {
            if prefix.ends_with('/') && out.contains(prefix.as_str()) {
                out = out.replace(prefix.as_str(), short);
            }
        }
        self.external_uris(&out)
    }

    /// Rewrite a whole bundle, whose keys are already in [`canonical`] order.
    pub(super) fn bundle(&mut self, bundle: &mut Value) {
        let Some(sections) = bundle.as_object_mut() else {
            return;
        };
        for name in NUMBERED_FIRST {
            if let Some(section) = sections.get_mut(*name) {
                self.member(name, section);
            }
        }
        for (name, section) in sections.iter_mut() {
            if !NUMBERED_FIRST.contains(&name.as_str()) {
                self.member(name, section);
            }
        }
    }

    /// Rewrite every string in `value`, except recorded source text, and drop
    /// credentials.
    fn apply(&mut self, value: &mut Value) {
        match value {
            Value::String(text) => *text = self.string(text),
            Value::Array(items) => items.iter_mut().for_each(|item| self.apply(item)),
            Value::Object(map) => {
                for (key, item) in map.iter_mut() {
                    self.member(key, item);
                }
            }
            Value::Null | Value::Bool(_) | Value::Number(_) => {}
        }
    }

    /// Rewrite the value an object holds under `key`.
    fn member(&mut self, key: &str, item: &mut Value) {
        if is_secret_key(key) {
            *item = Value::String(REDACTED.to_owned());
        } else if !VERBATIM_KEYS.contains(&key) {
            self.apply(item);
        }
    }

    /// Name a file outside the workspace and home by its directory's number
    /// and its own name: `[external]/<number>/<name>`. Files in one directory
    /// share the number, so an autoload index and the files it names keep
    /// their relationship, and two directories stay distinct.
    fn external_path(&mut self, path: &Path) -> String {
        let directory = path.parent().unwrap_or(path);
        let directory = self
            .store
            .canonicalize(directory)
            .unwrap_or_else(|_| directory.to_path_buf());
        // The canonical URI spelling, so separators and drive-letter case do
        // not make two directories of one.
        let key = crate::canonical_file_uri(&directory).map_or_else(
            || directory.to_string_lossy().into_owned(),
            |uri| uri.as_str().trim_end_matches('/').to_owned(),
        );
        let name = path
            .file_name()
            .map_or_else(Default::default, |name| name.to_string_lossy());
        format!("{EXTERNAL}{}/{name}", self.number(key))
    }

    fn number(&mut self, key: String) -> usize {
        let next = self.external.len() + 1;
        *self.external.entry(key).or_insert(next)
    }

    /// `text` with each `file:` URI in its external form. The workspace and
    /// home rules have already run, so any such URI left names a file outside
    /// both. A URI with one slash after the scheme counts too (RFC 8089).
    fn external_uris(&mut self, text: &str) -> String {
        let mut out = String::with_capacity(text.len());
        let mut rest = text;
        while let Some(at) = file_uri_start(rest) {
            out.push_str(&rest[..at]);
            let tail = &rest[at..];
            let end = tail
                .find(|c: char| {
                    c.is_whitespace()
                        || matches!(c, '"' | '\'' | '`' | '<' | '>' | '(' | ')' | '[' | ']')
                })
                .unwrap_or(tail.len());
            out.push_str(&self.external_uri(&tail[..end]));
            rest = &tail[end..];
        }
        out.push_str(rest);
        out
    }

    /// One `file:` URI in its external form, keeping any query or fragment. A
    /// URI that names no local path is numbered whole.
    fn external_uri(&mut self, uri: &str) -> String {
        let (location, suffix) = uri.split_at(uri.find(['?', '#']).unwrap_or(uri.len()));
        let path = Uri::from_str(location)
            .ok()
            .and_then(|uri| uri.to_file_path().map(std::borrow::Cow::into_owned));
        let label = match path {
            Some(path) => self.external_path(&path),
            None => format!("{EXTERNAL}{}", self.number(location.to_owned())),
        };
        format!("{label}{suffix}")
    }
}

/// The autoload index as the edge records it: relative to the workspace or
/// home, else a URI for the redaction pass to number, so that distinct
/// indexes stay distinct during replay.
pub(super) fn autoload_index_path(index: &Path, root: &Path, home: Option<&Path>) -> String {
    let relative = |path: &Path| {
        path.to_string_lossy()
            .replace(std::path::MAIN_SEPARATOR, "/")
    };
    if let Ok(path) = index.strip_prefix(root) {
        return relative(path);
    }
    if let Some(path) = home.and_then(|home| index.strip_prefix(home).ok()) {
        return format!("~/{}", relative(path));
    }
    crate::canonical_file_uri(index).map_or_else(|| relative(index), |uri| uri.as_str().to_owned())
}

/// Where the first `file:/` that starts a word begins.
fn file_uri_start(text: &str) -> Option<usize> {
    const SCHEME: &str = "file:/";
    let in_scheme = |c: char| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.');
    text.match_indices(SCHEME)
        .map(|(at, _)| at)
        .find(|&at| !text[..at].ends_with(in_scheme))
}

fn with_slash(short: &str) -> String {
    if short.is_empty() {
        String::new()
    } else {
        format!("{short}/")
    }
}

fn is_secret_key(key: &str) -> bool {
    let lower = key.to_ascii_lowercase();
    SECRET_KEY_ENDINGS
        .iter()
        .any(|ending| lower.ends_with(ending))
}

/// An INI file's text with every credential's value replaced, so the file
/// can be recorded whole and still be posted.
pub(super) fn ini(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for line in text.split_inclusive('\n') {
        let body = line.trim_end_matches(['\r', '\n']);
        let ending = &line[body.len()..];
        match body.split_once(['=', ':']) {
            Some((key, _))
                if !key.trim_start().starts_with(['#', ';']) && is_secret_key(key.trim()) =>
            {
                out.push_str(key.trim_end());
                out.push_str(" = ");
                out.push_str(REDACTED);
                out.push_str(ending);
            }
            _ => out.push_str(line),
        }
    }
    out
}

/// `value` with every object's keys in sorted order.
///
/// `serde_json` keeps insertion order when another crate in the build turns
/// on `preserve_order` and sorts otherwise, so the CLI and the server binary
/// would print the same bundle differently. Sorting here makes the bytes the
/// same under either build.
pub(super) fn canonical(value: Value) -> Value {
    match value {
        Value::Array(items) => Value::Array(items.into_iter().map(canonical).collect()),
        Value::Object(map) => {
            let mut entries: Vec<(String, Value)> = map.into_iter().collect();
            entries.sort_by(|a, b| a.0.cmp(&b.0));
            let mut sorted = Map::new();
            for (key, item) in entries {
                sorted.insert(key, canonical(item));
            }
            Value::Object(sorted)
        }
        other => other,
    }
}

/// The current user's home directory, from the platform's own variable.
pub(super) fn home_dir() -> Option<std::path::PathBuf> {
    let var = if cfg!(windows) { "USERPROFILE" } else { "HOME" };
    std::env::var_os(var)
        .filter(|value| !value.is_empty())
        .map(std::path::PathBuf::from)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use tcl_lsp_core::vfs::NativeStore;

    #[test]
    fn autoload_index_paths_are_relative_to_the_workspace_and_home() {
        let home = Path::new("/home/ada");
        let root = home.join("project");
        assert_eq!(
            autoload_index_path(&root.join("lib/tclIndex"), &root, Some(home)),
            "lib/tclIndex"
        );
        assert_eq!(
            autoload_index_path(&home.join("lib/tclIndex"), &root, Some(home)),
            "~/lib/tclIndex"
        );
    }

    fn redactor() -> Redactor<'static> {
        Redactor::new(
            Path::new("/home/ada/work/proj"),
            Some(Path::new("/home/ada")),
            &NativeStore,
        )
    }

    #[test]
    fn workspace_paths_and_uris_become_relative() {
        let mut r = redactor();
        assert_eq!(
            r.string("file:///home/ada/work/proj/lib/a.tcl"),
            "lib/a.tcl"
        );
        assert_eq!(r.string("/home/ada/work/proj/lib/a.tcl"), "lib/a.tcl");
        assert_eq!(r.string("/home/ada/work/proj"), ".");
        assert_eq!(r.string("see /home/ada/work/proj/x.tcl:3"), "see x.tcl:3");
    }

    #[test]
    fn the_home_directory_becomes_a_tilde() {
        let mut r = redactor();
        assert_eq!(r.string("/home/ada/.local/lib/tcl"), "~/.local/lib/tcl");
        assert_eq!(r.string("file:///home/ada/lib/x.tcl"), "~/lib/x.tcl");
        assert_eq!(r.string("/usr/share/tcl8.6"), "/usr/share/tcl8.6");
    }

    #[cfg(unix)]
    #[test]
    fn a_file_uri_outside_the_workspace_and_home_is_named_by_number() {
        let mut r = redactor();
        assert_eq!(
            r.string("file:///private/customer-a/lib/out.tcl"),
            "[external]/1/out.tcl"
        );
        assert_eq!(
            r.string("file:///private/customer-b/lib/out.tcl"),
            "[external]/2/out.tcl"
        );
        assert_eq!(
            r.string(
                "see file:///private/customer-a/lib/tclIndex#L3 and file:///home/ada/work/proj/a.tcl"
            ),
            "see [external]/1/tclIndex#L3 and a.tcl"
        );
        assert_eq!(
            r.string("file:/private/customer-a/lib/out.tcl"),
            "[external]/1/out.tcl"
        );
        let drive = r.string("not profile:/x, but file:/C:/Users/ada/x.tcl");
        assert!(
            drive.starts_with("not profile:/x, but [external]/3"),
            "{drive}"
        );
        assert!(!drive.contains("Users"), "{drive}");
    }

    #[cfg(unix)]
    #[test]
    fn a_linked_directory_has_the_number_of_the_directory() {
        let dir = std::env::temp_dir().join(format!("redact-link-3135-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("real")).unwrap();
        std::os::unix::fs::symlink(dir.join("real"), dir.join("link")).unwrap();
        let mut r = redactor();
        let names = ["real", "link"].map(|name| {
            let uri = crate::canonical_file_uri(dir.join(name).join("a.tcl")).unwrap();
            r.string(uri.as_str())
        });
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(names, ["[external]/1/a.tcl"; 2]);
    }

    #[cfg(unix)]
    #[test]
    fn what_a_replay_ignores_does_not_shift_the_numbers() {
        let mut bundle = json!({
            "index": "file:///private/cache/x",
            "loadTree": "file:///private/lib/x",
        });
        redactor().bundle(&mut bundle);
        assert_eq!(
            bundle,
            json!({ "index": "[external]/2/x", "loadTree": "[external]/1/x" })
        );
    }

    #[test]
    fn a_sibling_with_a_longer_name_is_not_the_workspace() {
        let mut r = redactor();
        assert_eq!(
            r.string("/home/ada/work/project2/x.tcl"),
            "~/work/project2/x.tcl"
        );
    }

    #[test]
    fn credentials_are_dropped_and_source_is_kept() {
        let mut r = redactor();
        let mut value = json!({
            "apiToken": "abc",
            "semanticTokens": true,
            "text": "source /home/ada/work/proj/x.tcl",
            "uri": "file:///home/ada/work/proj/x.tcl",
        });
        r.bundle(&mut value);
        assert_eq!(value["apiToken"], REDACTED);
        assert_eq!(value["semanticTokens"], true);
        assert_eq!(value["text"], "source /home/ada/work/proj/x.tcl");
        assert_eq!(value["uri"], "x.tcl");
    }

    #[test]
    fn an_ini_keeps_everything_but_credentials() {
        let text = "[global]\ndialect = tcl8.6\napiToken = abc\r\n# token = commented\n";
        assert_eq!(
            ini(text),
            "[global]\ndialect = tcl8.6\napiToken = [redacted]\r\n# token = commented\n"
        );
    }

    #[test]
    fn canonical_sorts_keys_at_every_depth() {
        let value = canonical(json!({ "b": { "z": 1, "a": 2 }, "a": [ { "y": 1, "x": 2 } ] }));
        assert_eq!(
            serde_json::to_string(&value).unwrap(),
            r#"{"a":[{"x":2,"y":1}],"b":{"a":2,"z":1}}"#
        );
    }
}
