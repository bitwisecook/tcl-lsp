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
//! root becomes a relative path and the home directory becomes `~`. That is
//! what keeps a user's directory layout out of a public issue, and it is also
//! what lets a replay in a temporary directory produce the same bundle.
//! Values under a key that names a credential are dropped outright.

use std::path::Path;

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
        out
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
    let digest = crate::sha256_hex(index.as_os_str().as_encoded_bytes());
    format!("[external]/{digest}/tclIndex")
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
