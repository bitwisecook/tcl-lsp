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
//! URI outside both is named by the fingerprint of its directory. That is
//! what keeps a user's directory layout out of a public issue, and it is also
//! what lets a replay in a temporary directory produce the same bundle.
//! Values under a key that names a credential are dropped outright.

use std::path::Path;
use std::str::FromStr;

use tower_lsp_server::ls_types::Uri;

use serde_json::{Map, Value};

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

/// The prefix of a file or directory outside the workspace and home.
const EXTERNAL: &str = "[external]/";

/// The replacement for a credential's value.
pub(super) const REDACTED: &str = "[redacted]";

/// Rewrites absolute paths and URIs to their workspace-relative form.
#[derive(Debug, Clone)]
pub(super) struct Redactor {
    /// `(prefix, replacement)`, longest prefix first.
    rules: Vec<(String, String)>,
}

impl Redactor {
    /// A redactor for a workspace at `root`, run by a user whose home is
    /// `home`. Both are spelt as a `file:` URI and as a path, so a URI in a
    /// location and a path in a hover both lose the prefix.
    pub(super) fn new(root: &Path, home: Option<&Path>) -> Self {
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
        Self { rules }
    }

    /// Rewrite one string.
    pub(super) fn string(&self, text: &str) -> String {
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
        external_uris(&out)
    }

    /// Rewrite every string in `value`, except recorded source text, and drop
    /// credentials.
    pub(super) fn apply(&self, value: &mut Value) {
        match value {
            Value::String(text) => *text = self.string(text),
            Value::Array(items) => items.iter_mut().for_each(|item| self.apply(item)),
            Value::Object(map) => {
                for (key, item) in map.iter_mut() {
                    if is_secret_key(key) {
                        *item = Value::String(REDACTED.to_owned());
                    } else if !VERBATIM_KEYS.contains(&key.as_str()) {
                        self.apply(item);
                    }
                }
            }
            Value::Null | Value::Bool(_) | Value::Number(_) => {}
        }
    }
}

/// Name the autoload index without exposing a path outside the workspace
/// and home. Its fingerprint keeps distinct indexes distinct during replay.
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
    external_path(index)
}

/// Replace each directory fingerprint in a canonical bundle by its rank in
/// reading order: `[external]/1/out.tcl`. A path can be guessed from its hash,
/// and one path has one hash in every report; a rank says only which files of
/// this report share a directory, and a replay counts the same way.
pub(super) fn number_external_directories(value: &mut Value) {
    number_external(value, &mut Vec::new());
}

fn number_external(value: &mut Value, seen: &mut Vec<String>) {
    match value {
        Value::String(text) => {
            if let Some(numbered) = numbered(text, seen) {
                *text = numbered;
            }
        }
        Value::Array(items) => items
            .iter_mut()
            .for_each(|item| number_external(item, seen)),
        Value::Object(map) => map
            .iter_mut()
            .filter(|(key, _)| !VERBATIM_KEYS.contains(&key.as_str()))
            .for_each(|(_, item)| number_external(item, seen)),
        Value::Null | Value::Bool(_) | Value::Number(_) => {}
    }
}

fn numbered(text: &str, seen: &mut Vec<String>) -> Option<String> {
    const DIGEST: usize = 64;
    let mut parts = text.split(EXTERNAL);
    let mut out = parts.next()?.to_owned();
    let mut changed = false;
    for part in parts {
        out.push_str(EXTERNAL);
        let digest = part
            .get(..DIGEST)
            .filter(|digest| digest.bytes().all(|b| b.is_ascii_hexdigit()));
        let Some(digest) = digest else {
            out.push_str(part);
            continue;
        };
        let rank = seen
            .iter()
            .position(|known| known == digest)
            .unwrap_or_else(|| {
                seen.push(digest.to_owned());
                seen.len() - 1
            });
        out.push_str(&(rank + 1).to_string());
        out.push_str(&part[DIGEST..]);
        changed = true;
    }
    changed.then_some(out)
}

/// Name a file outside the workspace and home by its directory's fingerprint
/// and its own name: `[external]/<fingerprint>/<name>`. Files in one
/// directory share the fingerprint, so an autoload index and the files it
/// names keep their relationship, and two directories stay distinct.
fn external_path(path: &Path) -> String {
    let directory = path.parent().unwrap_or(path);
    // One directory reached through a symlink and directly is one directory.
    let resolved = std::fs::canonicalize(directory);
    let directory = resolved.as_deref().unwrap_or(directory);
    // The canonical URI spelling, so an index path and a definition URI
    // reach one key whatever their separators or drive-letter case.
    let key = crate::canonical_file_uri(directory).map_or_else(
        || directory.to_string_lossy().into_owned(),
        |uri| uri.as_str().trim_end_matches('/').to_owned(),
    );
    let digest = crate::sha256_hex(key.as_bytes());
    let name = path
        .file_name()
        .map_or_else(Default::default, |name| name.to_string_lossy());
    format!("{EXTERNAL}{digest}/{name}")
}

/// `text` with each `file:` URI in its external form. The workspace and home
/// rules have already run, so any such URI left names a file outside both.
fn external_uris(text: &str) -> String {
    // RFC 8089 also allows the short form, `file:/C:/lib/x.tcl`.
    const SCHEME: &str = "file:/";
    if !text.contains(SCHEME) {
        return text.to_owned();
    }
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find(SCHEME) {
        out.push_str(&rest[..at]);
        let tail = &rest[at..];
        let end = tail
            .find(|c: char| {
                c.is_whitespace()
                    || matches!(c, '"' | '\'' | '`' | '<' | '>' | '(' | ')' | '[' | ']')
            })
            .unwrap_or(tail.len());
        out.push_str(&external_uri(&tail[..end]));
        rest = &tail[end..];
    }
    out.push_str(rest);
    out
}

/// One `file:` URI in its external form, keeping any query or fragment. A
/// URI that names no local path is fingerprinted whole.
fn external_uri(uri: &str) -> String {
    let (location, suffix) = uri.split_at(uri.find(['?', '#']).unwrap_or(uri.len()));
    let label = Uri::from_str(location)
        .ok()
        .and_then(|uri| uri.to_file_path().map(|path| external_path(&path)))
        .unwrap_or_else(|| format!("{EXTERNAL}{}", crate::sha256_hex(location.as_bytes())));
    format!("{label}{suffix}")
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

    #[test]
    fn autoload_index_paths_keep_their_identity_without_external_directories() {
        let home = Path::new("/home/ada");
        let root = home.join("project");
        let external = Path::new("/private/customer-a/tclIndex");
        let label = autoload_index_path(external, &root, Some(home));

        assert_eq!(
            autoload_index_path(&root.join("lib/tclIndex"), &root, Some(home)),
            "lib/tclIndex"
        );
        assert_eq!(
            autoload_index_path(&home.join("lib/tclIndex"), &root, Some(home)),
            "~/lib/tclIndex"
        );
        assert!(label.starts_with("[external]/"));
        assert!(!label.contains("customer-a"));
        assert_eq!(
            label,
            autoload_index_path(external, Path::new("/tmp/replay/workspace"), Some(home))
        );
        assert_ne!(
            label,
            autoload_index_path(Path::new("/private/customer-b/tclIndex"), &root, Some(home))
        );
    }

    fn redactor() -> Redactor {
        Redactor::new(
            Path::new("/home/ada/work/proj"),
            Some(Path::new("/home/ada")),
        )
    }

    #[test]
    fn workspace_paths_and_uris_become_relative() {
        let r = redactor();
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
        let r = redactor();
        assert_eq!(r.string("/home/ada/.local/lib/tcl"), "~/.local/lib/tcl");
        assert_eq!(r.string("file:///home/ada/lib/x.tcl"), "~/lib/x.tcl");
        assert_eq!(r.string("/usr/share/tcl8.6"), "/usr/share/tcl8.6");
    }

    #[cfg(unix)]
    #[test]
    fn a_file_uri_outside_the_workspace_and_home_is_named_by_fingerprint() {
        let r = redactor();
        let index = autoload_index_path(
            Path::new("/private/customer-a/lib/tclIndex"),
            Path::new("/home/ada/work/proj"),
            Some(Path::new("/home/ada")),
        );
        let basis = index.strip_suffix("/tclIndex").expect("an index label");
        let named = r.string("file:///private/customer-a/lib/out.tcl");
        assert_eq!(named, format!("{basis}/out.tcl"));
        assert!(!named.contains("customer-a"));
        assert_eq!(
            r.string(
                "see file:///private/customer-a/lib/out.tcl#L3 and file:///home/ada/work/proj/a.tcl"
            ),
            format!("see {basis}/out.tcl#L3 and a.tcl")
        );
        assert_ne!(
            r.string("file:///private/customer-b/lib/out.tcl"),
            named,
            "a different directory keeps a different name"
        );
        assert_eq!(
            Redactor::new(Path::new("/tmp/replay/ws"), Some(Path::new("/home/ada")))
                .string("file:///private/customer-a/lib/out.tcl"),
            named,
            "the name does not depend on the workspace"
        );
    }

    #[cfg(unix)]
    #[test]
    fn external_directories_are_numbered_in_reading_order_3135() {
        let r = redactor();
        let mut value = json!([
            r.string("file:///private/customer-b/out.tcl"),
            { "text": r.string("file:///private/customer-a/out.tcl") },
            r.string("see file:///private/customer-a/a.tcl#L3 and file:///private/customer-b/b.tcl"),
            r.string("source file:/C:/private/x.tcl"),
            "[external]/not-a-digest/x.tcl",
        ]);
        number_external_directories(&mut value);
        assert_eq!(value[0], "[external]/1/out.tcl");
        assert_ne!(value[1]["text"], "[external]/2/out.tcl");
        assert_eq!(value[2], "see [external]/2/a.tcl#L3 and [external]/1/b.tcl");
        assert_eq!(value[3], "source [external]/3/x.tcl");
        assert_eq!(value[4], "[external]/not-a-digest/x.tcl");
    }

    #[cfg(unix)]
    #[test]
    fn a_directory_reached_through_a_symlink_keeps_one_name_3135() {
        let base = std::env::temp_dir().join(format!("tcl-lsp-3135-{}", std::process::id()));
        std::fs::create_dir_all(base.join("real")).expect("fixture directory");
        std::os::unix::fs::symlink(base.join("real"), base.join("link")).expect("fixture link");
        let names = ["real", "link"].map(|dir| external_path(&base.join(dir).join("x.tcl")));
        std::fs::remove_dir_all(&base).expect("fixture removed");
        assert_eq!(names[0], names[1]);
    }

    #[test]
    fn a_sibling_with_a_longer_name_is_not_the_workspace() {
        let r = redactor();
        assert_eq!(
            r.string("/home/ada/work/project2/x.tcl"),
            "~/work/project2/x.tcl"
        );
    }

    #[test]
    fn credentials_are_dropped_and_source_is_kept() {
        let r = redactor();
        let mut value = json!({
            "apiToken": "abc",
            "semanticTokens": true,
            "text": "source /home/ada/work/proj/x.tcl",
            "uri": "file:///home/ada/work/proj/x.tcl",
        });
        r.apply(&mut value);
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
