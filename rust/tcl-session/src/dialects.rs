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

//! Dialect selection shared by the editor, CLI and MCP.

use crate::dialect_choice::{DialectChoice, DialectTier};

/// Inputs to [`resolve_dialect`]. The host supplies its own session default.
#[derive(Debug, Default, Clone, Copy)]
pub struct DialectInputs<'a> {
    /// A dialect already selected explicitly for this document.
    pub document_override: Option<&'a str>,
    /// The editor ID, when the document has one. Only the bare `tcl` ID
    /// enables detection. Without an editor ID, detection is enabled.
    pub editor_language_id: Option<&'a str>,
    /// The source to scan for authored hints.
    pub source: &'a str,
    /// The filename or URI, also used for the folder lookup.
    pub filename: Option<&'a str>,
    /// The fallback after document, filename and folder selection.
    pub session_default: &'a str,
}

/// Resolve a document dialect, consulting the host's special basename route
/// only after document overrides and explicit non-Tcl editor IDs. That route
/// also takes precedence over versioned Tcl IDs. For generic Tcl, the registry
/// checks authored hints before the filename. The deepest matching folder and
/// the session default are the final tiers.
#[must_use]
pub fn resolve_dialect<'a>(
    inputs: DialectInputs<'a>,
    basename_dialect: impl FnOnce() -> Option<&'a str>,
    folders: impl IntoIterator<Item = (&'a str, &'a str)>,
) -> &'a str {
    choose_dialect(inputs, basename_dialect, folders).dialect
}

/// [`resolve_dialect`] with the tier that decided it and those checked before.
#[must_use]
pub fn choose_dialect<'a>(
    inputs: DialectInputs<'a>,
    basename_dialect: impl FnOnce() -> Option<&'a str>,
    folders: impl IntoIterator<Item = (&'a str, &'a str)>,
) -> DialectChoice<'a> {
    let mut choice = DialectChoice::default();
    if let Some(dialect) = inputs.document_override {
        return choice.chose(
            dialect,
            DialectTier::Document,
            "tcl-lsp.setDocumentDialectOverride",
        );
    }
    choice.passed(DialectTier::Document);
    let explicit = inputs
        .editor_language_id
        .filter(|id| *id != "tcl")
        .and_then(dialect_from_language_id);
    let named = "the editor's language id";
    if let Some(dialect) = explicit.filter(|dialect| !dialect.starts_with("tcl")) {
        return choice.chose(dialect, DialectTier::LanguageId, named);
    }
    if let Some(dialect) = basename_dialect() {
        return choice.chose(
            dialect,
            DialectTier::Filename,
            "a BIG-IP configuration file name",
        );
    }
    if let Some(dialect) = explicit {
        return choice.chose(dialect, DialectTier::LanguageId, named);
    }
    if matches!(inputs.editor_language_id, None | Some("tcl")) {
        let source = tcl_lexer::normalise_lone_cr(inputs.source);
        if let Some((dialect, tier)) =
            tcl_registry::dialects::detect_dialect_with_tier(&source, inputs.filename)
        {
            choice.passed_detection_before(tier);
            return choice.chose(dialect, DialectTier::Detected(tier), tier.describe());
        }
        choice.passed_detection();
    }
    choice.passed(DialectTier::LanguageId);
    if let Some(dialect) = inputs
        .filename
        .and_then(|filename| folder_dialect_for(filename, folders))
    {
        return choice.chose(
            dialect,
            DialectTier::Folder,
            "the workspace folder's dialect",
        );
    }
    choice.passed(DialectTier::Folder);
    choice.chose(
        inputs.session_default,
        DialectTier::Session,
        "the session dialect",
    )
}

/// Resolve a source input without editor IDs or workspace settings.
#[must_use]
pub fn resolve_source_dialect<'a>(
    source: &'a str,
    filename: Option<&'a str>,
    session_default: &'a str,
) -> &'a str {
    resolve_dialect(
        DialectInputs {
            source,
            filename,
            session_default,
            ..DialectInputs::default()
        },
        || None,
        [],
    )
}

/// Detect from the supplied source as-is, then from its filename. A caller
/// selecting across multiple documents can distinguish an abstention from a
/// known dialect without substituting its invocation default.
#[must_use]
pub fn detected_dialect(source: &str, filename: Option<&str>) -> Option<&'static str> {
    let detected = tcl_registry::dialects::detect_dialect(source, filename, "");
    (!detected.is_empty()).then_some(detected)
}

/// Resolve an editor ID through the contributed language identities. The bare
/// `tcl` ID maps to the default environment for profile lookup and triggers
/// detection when used in [`resolve_dialect`].
#[must_use]
pub fn dialect_from_language_id(language_id: &str) -> Option<&'static str> {
    let language_id = if language_id == "tcl" {
        tcl_dialect::model::DEFAULT_ENVIRONMENT_ID
    } else {
        language_id
    };
    tcl_registry::model::resolve_language_id(language_id)
        .map(|environment| environment.unit_profile().name)
}

/// Synthesise the editor ID for a closed file. A mapped extension has the same
/// precedence as a specific editor ID.
#[must_use]
pub fn closed_file_language_id(filename: &str) -> &'static str {
    tcl_registry::dialect_from_extension(filename).unwrap_or("tcl")
}

/// Prefer the session override. The host can defer reading its configured
/// default until it is needed.
pub async fn session_dialect_from(
    session_override: Option<String>,
    configured_default: impl Future<Output = String>,
) -> String {
    match session_override {
        Some(dialect) => dialect,
        None => configured_default.await,
    }
}

/// Fill in folder dialects from configuration wherever the host did not
/// supply an override for that same folder key.
#[must_use]
pub fn merge_folder_dialect_overrides<F>(
    mut overrides: Vec<(F, String)>,
    configured: impl IntoIterator<Item = (F, String)>,
    key: impl Fn(&F) -> &str,
) -> Vec<(F, String)> {
    for (folder, dialect) in configured {
        if !overrides
            .iter()
            .any(|(entry, _)| key(entry) == key(&folder))
        {
            overrides.push((folder, dialect));
        }
    }
    overrides
}

/// Select the longest matching folder key, keeping the first at equal length.
#[must_use]
pub fn folder_dialect_for<'a>(
    target: &str,
    folders: impl IntoIterator<Item = (&'a str, &'a str)>,
) -> Option<&'a str> {
    longest_folder_match(target, folders)
}

/// Select the value of the longest matching folder URI, keeping the first tie.
#[must_use]
pub fn longest_folder_match<'a, T>(
    target: &str,
    folders: impl IntoIterator<Item = (&'a str, T)>,
) -> Option<T> {
    let mut best = None;
    for (folder, value) in folders {
        let len = folder.len();
        if best.as_ref().is_none_or(|(longest, _)| len > *longest)
            && uri_under_folder(target, folder)
        {
            best = Some((len, value));
        }
    }
    best.map(|(_, value)| value)
}

/// Match a literal URI against a folder at a path boundary. Trailing slashes
/// on the folder do not affect containment.
#[must_use]
pub fn uri_under_folder(uri: &str, folder: &str) -> bool {
    let trimmed = folder.trim_end_matches('/');
    uri == trimmed
        || uri
            .strip_prefix(trimmed)
            .is_some_and(|rest| rest.starts_with('/'))
}
