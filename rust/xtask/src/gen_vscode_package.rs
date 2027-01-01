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

//! Generate the `tclLsp.*` configuration sections of `editors/vscode/package.json`
//! from the `DiagCode` catalogue + the formatter settings catalogue — the
//! native successor to the `package.json` half of `scripts/codegen/editor_settings.py`.
//!
//! The manifest is parsed, its generated `tclLsp.*` sections are rebuilt, and
//! it is re-serialised with stock `serde_json::to_string_pretty` — which is
//! byte-identical to the committed 2-space-indented manifest, so the
//! hand-written sections (`General`, `Features`, `Runtime Validation`, `AI`, …)
//! round-trip untouched and only the `Formatting — *` / `Diagnostics — *` /
//! `Optimiser` sections change.
//!
//! The `workspaceContains:` activation glob is generated the same way, from
//! `tcl_registry::dialects::TCL_SOURCE_EXTENSIONS` — the same list the server
//! indexes and watches — so the manifest cannot drift from the extension set.

use std::process::ExitCode;

use anyhow::{Context, Result};
use serde_json::{Map, Value, json};
use tcl_compiler::analyser::NonAsciiMode;
use tcl_compiler::optimiser::profiles::{DEFAULT_EDITOR_PROFILE, OptimisationProfile};
use tcl_core_types::{DiagCode, DocRow};
use tcl_lsp_core::formatting::FormatterConfig;

/// The profile tiers every editor's picker is built from.
const PROFILES: [OptimisationProfile; OptimisationProfile::ALL.len()] = OptimisationProfile::ALL;

use crate::util::{repo_root, write_if_changed};

const PACKAGE_JSON: &str = "editors/vscode/package.json";
const FEATURE_DEFAULTS_TS: &str = "editors/vscode/src/generated/featureDefaults.ts";

/// The section grouping (key, title) in table order — mirrors
/// `shared/codes.py::SECTIONS`; the three `irules*` keys share the iRules title.
const SECTIONS: &[(&str, &str)] = &[
    ("error", "Diagnostics — Errors"),
    ("warning", "Diagnostics — Style & Best Practice"),
    ("variable", "Diagnostics — Variables"),
    ("security", "Diagnostics — Security"),
    ("hint", "Diagnostics — Hints"),
    ("shimmer", "Diagnostics — Shimmer"),
    ("taint", "Diagnostics — Taint"),
    ("irules", "Diagnostics — iRules"),
    ("irules_security", "Diagnostics — iRules"),
    ("irules_variable", "Diagnostics — iRules"),
    ("bigip", "Diagnostics — BIG-IP Configuration"),
    ("xc", "Diagnostics — XC Translatability"),
    ("sslictcl", "Diagnostics — SslicTcl"),
    ("tclpkg", "Diagnostics — Package Manager"),
];

/// A user-configurable diagnostic row: `(code, default_on, description)`.
type DiagRow = (&'static str, bool, &'static str);

/// A formatter setting: `field_name` (`snake_case`), its default (read off
/// `FormatterConfig::default()`, so the schema cannot drift from the formatter),
/// json-type, description, `enum` values, `enum` descriptions, minimum, maximum.
struct FmtSetting {
    field: &'static str,
    default: fn(&FormatterConfig) -> Value,
    json_type: &'static str,
    description: &'static str,
    enum_values: &'static [&'static str],
    enum_descriptions: &'static [&'static str],
    minimum: Option<i64>,
    maximum: Option<i64>,
}

impl FmtSetting {
    /// Baseline for struct-update construction: no enum choices and no numeric
    /// bounds, so each catalogue entry states only the fields that differ.
    const DEFAULT: Self = FmtSetting {
        field: "",
        default: |_| Value::Null,
        json_type: "",
        description: "",
        enum_values: &[],
        enum_descriptions: &[],
        minimum: None,
        maximum: None,
    };
}

/// `snake_case` → `camelCase` for VS Code setting keys.
fn snake_to_camel(name: &str) -> String {
    let mut out = String::new();
    let mut upper = false;
    for c in name.chars() {
        if c == '_' {
            upper = true;
        } else if upper {
            out.extend(c.to_uppercase());
            upper = false;
        } else {
            out.push(c);
        }
    }
    out
}

/// The scope for a generated `tclLsp.*` key (multi-folder workspaces reject
/// `window`-scoped settings in folder settings).
fn scope_for(key: &str) -> Option<&'static str> {
    const PREFIXES: &[(&str, &str)] = &[
        ("tclLsp.formatting.", "language-overridable"),
        ("tclLsp.style.", "language-overridable"),
        ("tclLsp.diagnosticSeverity.", "resource"),
        ("tclLsp.diagnostics.", "resource"),
        ("tclLsp.optimiser.", "resource"),
        ("tclLsp.shimmer.", "resource"),
    ];
    PREFIXES
        .iter()
        .find(|(p, _)| key.starts_with(p))
        .map(|(_, s)| *s)
}

/// Build one property object, prepending `scope` as the first key.
fn scoped_prop(key: &str, mut schema: Map<String, Value>) -> Value {
    if let Some(scope) = scope_for(key) {
        let mut with_scope = Map::new();
        with_scope.insert("scope".to_owned(), Value::String(scope.to_owned()));
        with_scope.append(&mut schema);
        Value::Object(with_scope)
    } else {
        Value::Object(schema)
    }
}

/// Render a formatter setting's VS Code schema (key order: type, default,
/// markdownDescription, [enum], [enumDescriptions], [minimum], [maximum],
/// order).
fn fmt_schema(s: &FmtSetting, order: usize) -> Map<String, Value> {
    let mut m = Map::new();
    m.insert("type".to_owned(), json!(s.json_type));
    m.insert(
        "default".to_owned(),
        (s.default)(&FormatterConfig::default()),
    );
    m.insert("markdownDescription".to_owned(), json!(s.description));
    if !s.enum_values.is_empty() {
        m.insert("enum".to_owned(), json!(s.enum_values));
    }
    if !s.enum_descriptions.is_empty() {
        m.insert("enumDescriptions".to_owned(), json!(s.enum_descriptions));
    }
    if let Some(min) = s.minimum {
        m.insert("minimum".to_owned(), json!(min));
    }
    if let Some(max) = s.maximum {
        m.insert("maximum".to_owned(), json!(max));
    }
    m.insert("order".to_owned(), json!(order));
    m
}

/// The 6 formatter sections. `order` starts at 2 (after `General`/`Features`).
fn formatter_sections() -> Vec<Value> {
    let sections = formatter_catalogue();
    sections
        .iter()
        .enumerate()
        .map(|(idx, (title, settings))| {
            let mut props = Map::new();
            for (i, s) in settings.iter().enumerate() {
                let key = format!("tclLsp.formatting.{}", snake_to_camel(s.field));
                props.insert(key.clone(), scoped_prop(&key, fmt_schema(s, i)));
            }
            json!({ "title": title, "order": 2 + idx, "properties": Value::Object(props) })
        })
        .collect()
}

/// User-configurable diagnostics grouped by section key.
fn diags_by_section() -> Vec<(&'static str, Vec<DiagRow>)> {
    let mut out: Vec<(&'static str, Vec<DiagRow>)> =
        SECTIONS.iter().map(|(k, _)| (*k, Vec::new())).collect();
    for c in DiagCode::ALL {
        if let DocRow::Diagnostic {
            section,
            default_on,
            internal: false,
            reserved: false,
            description,
            tag: _,
        } = c.doc_row()
        {
            let key = section.as_str();
            if let Some(entry) = out.iter_mut().find(|(k, _)| *k == key) {
                entry.1.push((c.as_str(), default_on, description));
            }
        }
    }
    for (_, v) in &mut out {
        v.sort_by_key(|(code, _, _)| *code);
    }
    out
}

/// Build the diagnostic sections (grouped by shared title, with the special
/// injected non-diagnostic properties).
fn diagnostic_sections() -> Vec<Value> {
    let by_section = diags_by_section();
    let base = 2 + formatter_catalogue().len();

    // Unique titles in declaration order + their `order` (base + first index).
    let mut ordered_titles: Vec<&str> = Vec::new();
    let mut title_order: Vec<(&str, usize)> = Vec::new();
    for (idx, (_, title)) in SECTIONS.iter().enumerate() {
        if !ordered_titles.contains(title) {
            ordered_titles.push(title);
            title_order.push((title, base + idx));
        }
    }

    let mut result = Vec::new();
    for title in &ordered_titles {
        // All diagnostics whose section maps to this title, in SECTIONS order.
        let diags: Vec<(&str, bool, &str)> = SECTIONS
            .iter()
            .filter(|(_, t)| t == title)
            .flat_map(|(k, _)| {
                by_section
                    .iter()
                    .find(|(sk, _)| sk == k)
                    .map_or_default(|(_, v)| v.clone())
            })
            .collect();
        if diags.is_empty() {
            continue;
        }

        let mut props = Map::new();
        inject_special_leading_props(title, &mut props);
        for (i, (code, default_on, description)) in diags.iter().enumerate() {
            let key = format!("tclLsp.diagnostics.{code}");
            let mut m = Map::new();
            m.insert("type".to_owned(), json!("boolean"));
            m.insert("default".to_owned(), json!(default_on));
            m.insert(
                "markdownDescription".to_owned(),
                json!(format!("**{code}:** {description}")),
            );
            m.insert("order".to_owned(), json!(i));
            props.insert(key.clone(), scoped_prop(&key, m));
            // Per-code severity override — how prominently the editor renders
            // this diagnostic. `default` keeps the analyser's emitted severity;
            // a user can raise a subtle hint like W211 to a warning/error.
            let sev_key = format!("tclLsp.diagnosticSeverity.{code}");
            let mut sm = Map::new();
            sm.insert("type".to_owned(), json!("string"));
            sm.insert("default".to_owned(), json!("default"));
            sm.insert(
                "enum".to_owned(),
                json!(["default", "error", "warning", "information", "hint"]),
            );
            sm.insert(
                "enumDescriptions".to_owned(),
                json!([
                    "Use the analyser's built-in severity",
                    "Report as an error",
                    "Report as a warning",
                    "Report as information",
                    "Report as a hint (faded)",
                ]),
            );
            sm.insert(
                "markdownDescription".to_owned(),
                json!(format!("Display severity for **{code}:** {description}")),
            );
            sm.insert("order".to_owned(), json!(i));
            props.insert(sev_key.clone(), scoped_prop(&sev_key, sm));
        }
        inject_special_trailing_props(title, diags.len(), &mut props);

        let order = title_order.iter().find(|(t, _)| t == title).unwrap().1;
        result.push(json!({ "title": title, "order": order, "properties": Value::Object(props) }));
    }
    result
}

/// The optimiser section.
fn optimiser_section(order: usize) -> Value {
    let mut opts: Vec<(&str, &str)> = DiagCode::ALL
        .iter()
        .filter_map(|c| match c.doc_row() {
            DocRow::Optimisation { description, .. } => Some((c.as_str(), description)),
            DocRow::Diagnostic { .. } => None,
        })
        .collect();
    opts.sort_by_key(|(code, _)| *code);

    let mut props = Map::new();
    props.insert(
        "tclLsp.optimiser.enabled".to_owned(),
        scoped_prop(
            "tclLsp.optimiser.enabled",
            json!({
                "type": "boolean",
                "default": true,
                "description": "Enable optimiser suggestions as diagnostics.",
                "order": 0,
            })
            .as_object()
            .unwrap()
            .clone(),
        ),
    );
    props.insert(
        "tclLsp.optimiser.profile".to_owned(),
        scoped_prop(
            "tclLsp.optimiser.profile",
            json!({
                "type": "string",
                // Both lists come from `OptimisationProfile::ALL`, the same
                // constant the JetBrains picker is generated from, so a new
                // tier reaches every editor or none.
                "enum": PROFILES.iter().map(|p| p.name()).collect::<Vec<_>>(),
                "default": DEFAULT_EDITOR_PROFILE.name(),
                "enumDescriptions": PROFILES
                    .iter()
                    .map(|p| p.description())
                    .collect::<Vec<_>>(),
                "markdownDescription": "Optimisation profile controlling which passes run as diagnostics. Individual `O1xx` toggles below override the profile when explicitly set.",
                "order": 1,
            })
            .as_object()
            .unwrap()
            .clone(),
        ),
    );
    for (i, (code, description)) in opts.iter().enumerate() {
        let key = format!("tclLsp.optimiser.{code}");
        let mut m = Map::new();
        m.insert("type".to_owned(), json!(["boolean", "null"]));
        m.insert("default".to_owned(), Value::Null);
        m.insert(
            "markdownDescription".to_owned(),
            json!(format!(
                "**{code}:** {description} (`null` = inherit from profile)"
            )),
        );
        m.insert("order".to_owned(), json!(i + 2));
        props.insert(key.clone(), scoped_prop(&key, m));
    }
    json!({ "title": "Optimiser", "order": order, "properties": Value::Object(props) })
}

/// Special properties prepended before the per-diagnostic toggles.
fn inject_special_leading_props(title: &str, props: &mut Map<String, Value>) {
    match title {
        "Diagnostics — Errors" => {
            let k = "tclLsp.diagnostics.exclude";
            props.insert(k.to_owned(), scoped_prop(k, json!({
                "type": "array",
                "items": {"type": "string"},
                "default": [],
                "markdownDescription": "Glob patterns for files that produce **no diagnostics at all** (#1556). A pattern containing `/` matches the workspace-folder-relative path (`generated/**`); one without matches the file name at any depth, gitignore-style (`*.gen.tcl`). Supports `*`, `?`, `[a-c]` classes, `**`, and `{a,b}` alternation. Every other feature (hover, navigation, formatting, indexing) keeps working on excluded files. Also configurable via the `[diagnostics] exclude` key of the layered config file (see docs/kcs/kcs-howto-exclude-files-from-diagnostics.md).",
                "order": -1,
            }).as_object().unwrap().clone()));
        }
        "Diagnostics — Style & Best Practice" => {
            let k1 = "tclLsp.style.lineLength";
            props.insert(k1.to_owned(), scoped_prop(k1, json!({
                "type": "integer",
                "default": tcl_lsp_core::source_style::DEFAULT_LINE_LENGTH,
                "minimum": 40,
                "markdownDescription": "Maximum line length for the **W111** diagnostic. Lines exceeding this limit are flagged.",
                "order": -2,
            }).as_object().unwrap().clone()));
            let k2 = "tclLsp.style.nonAscii";
            props.insert(k2.to_owned(), scoped_prop(k2, non_ascii_schema()));
        }
        "Diagnostics — Shimmer" => {
            let k = "tclLsp.shimmer.enabled";
            props.insert(k.to_owned(), scoped_prop(k, json!({
                "type": "boolean",
                "default": true,
                "markdownDescription": "Enable shimmer detection (internal representation changes). When disabled, all S-series diagnostics are suppressed.",
                "order": -1,
            }).as_object().unwrap().clone()));
        }
        _ => {}
    }
}

/// `tclLsp.style.nonAscii`, built from `NonAsciiMode` so its choices, their
/// descriptions, and its default are the analyser's own. The default is
/// `default` — the per-dialect choice the server makes when nothing sets the
/// key — rather than one concrete mode, which VS Code would echo for every
/// document and so pin iRules to the Tcl behaviour.
fn non_ascii_schema() -> Map<String, Value> {
    use std::fmt::Write as _;
    let mut bullets = String::new();
    for mode in NonAsciiMode::ALL {
        let _ = write!(
            bullets,
            "\n- **{}**: {}",
            mode.setting_name(),
            mode.description()
        );
    }
    json!({
        "type": "string",
        "default": NonAsciiMode::default().setting_name(),
        "enum": NonAsciiMode::ALL.iter().map(|m| m.setting_name()).collect::<Vec<_>>(),
        "enumDescriptions": NonAsciiMode::ALL.iter().map(|m| m.description()).collect::<Vec<_>>(),
        "markdownDescription": format!(
            "Controls how **W108** (non-ASCII character) is detected.\n{bullets}"
        ),
        "order": -1,
    })
    .as_object()
    .unwrap()
    .clone()
}

/// The trailing special property appended after the iRules toggles.
fn inject_special_trailing_props(title: &str, ndiags: usize, props: &mut Map<String, Value>) {
    if title == "Diagnostics — iRules" {
        let k = "tclLsp.diagnostics.genericVariablePatterns";
        props.insert(k.to_owned(), scoped_prop(k, json!({
            "type": "array",
            "items": {"type": "string"},
            "default": [],
            "markdownDescription": "Regex patterns for generic `static::` variable names (IRULE4002). Each pattern is matched case-insensitively against the bare name after stripping `static::`. Also configurable via the tcl-lsp config file (see docs/kcs/kcs-xdg-config.md).",
            "order": ndiags,
        }).as_object().unwrap().clone()));
    }
}

/// Whether `title` is one of the regenerated (generated) section titles.
fn is_generated_title(title: &str) -> bool {
    title == "Optimiser"
        || formatter_catalogue().iter().any(|(t, _)| *t == title)
        || SECTIONS.iter().any(|(_, t)| *t == title)
}

/// Rebuild the manifest text with the regenerated sections spliced in.
fn rebuild() -> Result<String> {
    let path = repo_root().join(PACKAGE_JSON);
    let text =
        std::fs::read_to_string(&path).with_context(|| format!("reading {}", path.display()))?;
    let mut manifest: Value = serde_json::from_str(&text).context("parsing package.json")?;

    let groups = manifest
        .get_mut("contributes")
        .and_then(|c| c.get_mut("configuration"))
        .and_then(Value::as_array_mut)
        .context("contributes.configuration is not an array")?;

    // Find the contiguous run of generated sections (first..=last by title).
    let first = groups
        .iter()
        .position(|g| {
            g.get("title")
                .and_then(Value::as_str)
                .is_some_and(is_generated_title)
        })
        .context("no generated sections found in package.json")?;
    let last = groups
        .iter()
        .rposition(|g| {
            g.get("title")
                .and_then(Value::as_str)
                .is_some_and(is_generated_title)
        })
        .unwrap();

    let mut regenerated = formatter_sections();
    regenerated.extend(diagnostic_sections());
    let next_order = regenerated
        .iter()
        .filter_map(|s| s.get("order").and_then(Value::as_u64))
        .max()
        .map_or(7, |m| usize::try_from(m).unwrap_or(usize::MAX) + 1);
    regenerated.push(optimiser_section(next_order));

    groups.splice(first..=last, regenerated);

    set_workspace_contains(&mut manifest)?;

    // Stock `serde_json` 2-space pretty-printing is byte-identical to the
    // committed manifest (a `to_string_pretty` round-trip is a no-op on the
    // hand-written sections), so no custom serialiser is needed.
    Ok(serde_json::to_string_pretty(&manifest)? + "\n")
}

/// The one `workspaceContains:` activation event, naming exactly the
/// extensions the server indexes, case-folded per character.
///
/// `workspaceContains` decides whether the extension activates on a workspace
/// **scan** — without it a workspace whose only Tcl files are `.impl` / `.exp`
/// / `.apl`, or upper-cased on Linux, gets no index and no workspace symbols
/// until a file is opened (`onLanguage:` covers only the opened-file path).
fn workspace_contains_event() -> String {
    format!(
        "workspaceContains:{}",
        tcl_registry::dialects::tcl_source_glob_any_case()
    )
}

/// Replace the manifest's `workspaceContains:` activation event with the
/// generated one, leaving the hand-written `onLanguage:` /
/// `onChatParticipant:` entries in place and in order.
fn set_workspace_contains(manifest: &mut Value) -> Result<()> {
    let events = manifest
        .get_mut("activationEvents")
        .and_then(Value::as_array_mut)
        .context("activationEvents is not an array")?;
    let generated = Value::String(workspace_contains_event());
    match events.iter().position(|e| {
        e.as_str()
            .is_some_and(|s| s.starts_with("workspaceContains:"))
    }) {
        Some(idx) => events[idx] = generated,
        None => events.push(generated),
    }
    Ok(())
}

/// The server's default for every `tclLsp.features.*` key, as the TypeScript
/// table the extension resolves an unset (`null`) toggle against.
fn feature_defaults_ts() -> String {
    use std::fmt::Write as _;
    let mut out = crate::util::license_banner("//");
    out.push_str(
        "\n// GENERATED by `cargo xtask gen-vscode-package` — do not edit.\n\
         // Source of truth: `tcl_lsp_core::feature_toggles`.\n\
         \n\
         /** What the server resolves each `tclLsp.features.*` key to when no layer sets it. */\n\
         export const SERVER_FEATURE_DEFAULTS: Readonly<Record<string, boolean>> = {\n",
    );
    for key in tcl_lsp_core::feature_toggles::KEYS {
        let on = tcl_lsp_core::feature_toggles::default_enabled(key);
        let _ = writeln!(out, "  {key}: {on},");
    }
    out.push_str("};\n");
    out
}

/// Write (or, with `check`, verify) the regenerated `package.json` and the
/// feature-defaults table.
pub fn run(check: bool) -> Result<ExitCode> {
    let outputs = [
        (PACKAGE_JSON, rebuild()?),
        (FEATURE_DEFAULTS_TS, feature_defaults_ts()),
    ];
    let mut stale = false;
    for (rel, content) in &outputs {
        let path = repo_root().join(rel);
        if check {
            let current = std::fs::read_to_string(&path).unwrap_or_default();
            if current != *content {
                eprintln!("{rel} is stale — run `cargo xtask gen-vscode-package`.");
                stale = true;
            }
        } else if write_if_changed(&path, content)? {
            eprintln!("wrote {rel}");
        }
    }
    if stale {
        return Ok(ExitCode::from(1));
    }
    if check {
        eprintln!("OK: {PACKAGE_JSON} and {FEATURE_DEFAULTS_TS} are in sync with the registries.");
    }
    Ok(ExitCode::SUCCESS)
}

/// The formatter settings catalogue (6 sections, 27 settings). Each default is
/// projected from `FormatterConfig::default()` — enums through their
/// `setting_name` spelling — so the server's formatter and the editor schema
/// share one declaration.
fn formatter_catalogue() -> Vec<(&'static str, Vec<FmtSetting>)> {
    vec![
        fmt_group_indentation(),
        fmt_group_braces_and_style(),
        fmt_group_line_length(),
        fmt_group_whitespace_and_comments(),
        fmt_group_blank_lines_and_file_format(),
        fmt_group_alignment(),
        fmt_group_docstrings(),
    ]
}

fn fmt_group_indentation() -> (&'static str, Vec<FmtSetting>) {
    (
        "Formatting — Indentation",
        vec![
            FmtSetting {
                field: "indent_size",
                default: |c| json!(c.indent_size),
                json_type: "integer",
                description: "Number of spaces per indentation level.",
                minimum: Some(1),
                maximum: Some(16),
                ..FmtSetting::DEFAULT
            },
            FmtSetting {
                field: "indent_style",
                default: |c| json!(c.indent_style.setting_name()),
                json_type: "string",
                description: "Use spaces or tabs for indentation.",
                enum_values: &["spaces", "tabs"],
                ..FmtSetting::DEFAULT
            },
            FmtSetting {
                field: "continuation_indent",
                default: |c| json!(c.continuation_indent),
                json_type: "integer",
                description: "Extra indentation for continuation lines.",
                minimum: Some(1),
                maximum: Some(16),
                ..FmtSetting::DEFAULT
            },
        ],
    )
}

fn fmt_group_braces_and_style() -> (&'static str, Vec<FmtSetting>) {
    (
        "Formatting — Braces & Style",
        vec![
            FmtSetting {
                field: "brace_style",
                default: |c| json!(c.brace_style.setting_name()),
                json_type: "string",
                description: "Brace placement style. K&R places the opening brace at the end of the line.",
                enum_values: &["k_and_r"],
                ..FmtSetting::DEFAULT
            },
            FmtSetting {
                field: "space_between_braces",
                default: |c| json!(c.space_between_braces),
                json_type: "boolean",
                description: "Insert spaces inside single-line braces: `{ body }` instead of `{body}`.",
                ..FmtSetting::DEFAULT
            },
            FmtSetting {
                field: "enforce_braced_variables",
                default: |c| json!(c.enforce_braced_variables),
                json_type: "boolean",
                description: "Rewrite `$var` as `${var}` for consistency.",
                ..FmtSetting::DEFAULT
            },
            FmtSetting {
                field: "enforce_braced_expr",
                default: |c| json!(c.enforce_braced_expr),
                json_type: "boolean",
                description: "Rewrite unbraced `expr` arguments as braced expressions.",
                ..FmtSetting::DEFAULT
            },
            FmtSetting {
                field: "expand_abbreviations",
                default: |c| json!(c.expand_abbreviations),
                json_type: "boolean",
                description: "Expand unique-prefix keyword abbreviations to their canonical spellings (`string le` becomes `string length`, `lsearch -noc` becomes `lsearch -nocase`). Ambiguous and unknown words are always left alone.",
                ..FmtSetting::DEFAULT
            },
            FmtSetting {
                field: "boolean_form",
                default: |c| json!(c.boolean_form.setting_name()),
                json_type: "string",
                description: "Spelling every boolean-consumed word is normalised to. Only consumption sites the registry proves boolean are rewritten, never a value-definition site such as `set flag yes`.",
                enum_values: &["true/false", "yes/no", "on/off", "0/1", "preserve"],
                ..FmtSetting::DEFAULT
            },
        ],
    )
}

fn fmt_group_line_length() -> (&'static str, Vec<FmtSetting>) {
    (
        "Formatting — Line Length & Wrapping",
        vec![
            FmtSetting {
                field: "max_line_length",
                default: |c| json!(c.max_line_length),
                json_type: "integer",
                description: "Hard limit for line length. Lines exceeding this are wrapped.",
                minimum: Some(40),
                ..FmtSetting::DEFAULT
            },
            FmtSetting {
                field: "goal_line_length",
                default: |c| json!(c.goal_line_length),
                json_type: "integer",
                description: "Soft target for line length. The formatter prefers to stay within this limit.",
                minimum: Some(40),
                ..FmtSetting::DEFAULT
            },
            FmtSetting {
                field: "expand_single_line_bodies",
                default: |c| json!(c.expand_single_line_bodies),
                json_type: "boolean",
                description: "Expand single-line command bodies onto multiple lines.",
                ..FmtSetting::DEFAULT
            },
            FmtSetting {
                field: "min_body_commands_for_expansion",
                default: |c| json!(c.min_body_commands_for_expansion),
                json_type: "integer",
                description: "Minimum commands in a body before it is expanded to multiple lines.",
                minimum: Some(1),
                ..FmtSetting::DEFAULT
            },
        ],
    )
}

fn fmt_group_whitespace_and_comments() -> (&'static str, Vec<FmtSetting>) {
    (
        "Formatting — Whitespace & Comments",
        vec![
            FmtSetting {
                field: "space_after_comment_hash",
                default: |c| json!(c.space_after_comment_hash),
                json_type: "boolean",
                description: "Ensure a space after `#` in comments.",
                ..FmtSetting::DEFAULT
            },
            FmtSetting {
                field: "trim_trailing_whitespace",
                default: |c| json!(c.trim_trailing_whitespace),
                json_type: "boolean",
                description: "Remove trailing whitespace from lines.",
                ..FmtSetting::DEFAULT
            },
            FmtSetting {
                field: "align_comments_to_code",
                default: |c| json!(c.align_comments_to_code),
                json_type: "boolean",
                description: "Align inline comments to a consistent column.",
                ..FmtSetting::DEFAULT
            },
            FmtSetting {
                field: "replace_semicolons_with_newlines",
                default: |c| json!(c.replace_semicolons_with_newlines),
                json_type: "boolean",
                description: "Replace `;` command separators with newlines.",
                ..FmtSetting::DEFAULT
            },
        ],
    )
}

fn fmt_group_blank_lines_and_file_format() -> (&'static str, Vec<FmtSetting>) {
    (
        "Formatting — Blank Lines & File Format",
        vec![
            FmtSetting {
                field: "blank_lines_between_procs",
                default: |c| json!(c.blank_lines_between_procs),
                json_type: "integer",
                description: "Number of blank lines between proc definitions.",
                minimum: Some(0),
                maximum: Some(5),
                ..FmtSetting::DEFAULT
            },
            FmtSetting {
                field: "blank_lines_between_blocks",
                default: |c| json!(c.blank_lines_between_blocks),
                json_type: "integer",
                description: "Number of blank lines between top-level blocks.",
                minimum: Some(0),
                maximum: Some(5),
                ..FmtSetting::DEFAULT
            },
            FmtSetting {
                field: "max_consecutive_blank_lines",
                default: |c| json!(c.max_consecutive_blank_lines),
                json_type: "integer",
                description: "Maximum number of consecutive blank lines to keep.",
                minimum: Some(1),
                maximum: Some(10),
                ..FmtSetting::DEFAULT
            },
            FmtSetting {
                field: "line_ending",
                default: |c| json!(c.line_ending),
                json_type: "string",
                description: "Line ending style for formatted output, and for newlines inserted by code actions.",
                enum_values: &["auto", "lf", "crlf", "cr"],
                enum_descriptions: &[
                    "Keep the line ending the file already uses.",
                    "Line feed (\\n).",
                    "Carriage return + line feed (\\r\\n).",
                    "Carriage return (\\r).",
                ],
                ..FmtSetting::DEFAULT
            },
            FmtSetting {
                field: "ensure_final_newline",
                default: |c| json!(c.ensure_final_newline),
                json_type: "boolean",
                description: "Ensure the file ends with a newline character.",
                ..FmtSetting::DEFAULT
            },
        ],
    )
}

fn fmt_group_alignment() -> (&'static str, Vec<FmtSetting>) {
    (
        "Formatting — Columns",
        vec![
            FmtSetting {
                field: "alignment",
                default: |c| json!(c.alignment.setting_name()),
                json_type: "string",
                description: "What happens to words padded into columns on neighbouring lines. `# tcl-lsp: format-begin alignment=align` turns it on for a part of a file.",
                enum_values: &["collapse", "preserve", "align"],
                enum_descriptions: &[
                    "One blank between words.",
                    "Columns that line up stay, and nothing is repaired.",
                    "Columns are found and repaired: rows that are off join them, and a longer word moves the whole column.",
                ],
                ..FmtSetting::DEFAULT
            },
            FmtSetting {
                field: "alignment_min_rows",
                default: |c| json!(c.alignment_min_rows),
                json_type: "integer",
                description: "How many rows must line up to make a column.",
                minimum: Some(2),
                maximum: Some(20),
                ..FmtSetting::DEFAULT
            },
            FmtSetting {
                field: "alignment_majority",
                default: |c| json!(c.alignment_majority),
                json_type: "integer",
                description: "More than this percentage of the rows must line up before the others are aligned with them.",
                minimum: Some(50),
                maximum: Some(99),
                ..FmtSetting::DEFAULT
            },
            FmtSetting {
                field: "alignment_max_gap",
                default: |c| json!(c.alignment_max_gap),
                json_type: "integer",
                description: "The widest gap, in blanks, that a column keeps behind its longest word. A wider one closes to one blank.",
                minimum: Some(1),
                maximum: Some(40),
                ..FmtSetting::DEFAULT
            },
            FmtSetting {
                field: "alignment_max_widen",
                default: |c| json!(c.alignment_max_widen),
                json_type: "integer",
                description: "How many columns a long word may push a column to the right. A longer word stays out of it.",
                minimum: Some(0),
                maximum: Some(200),
                ..FmtSetting::DEFAULT
            },
            FmtSetting {
                field: "alignment_number_rows",
                default: |c| json!(c.alignment_number_rows),
                json_type: "integer",
                description: "This many neighbouring rows of numbers are a table without any padding, when most of them line up. 0 turns this off.",
                minimum: Some(0),
                maximum: Some(100),
                ..FmtSetting::DEFAULT
            },
            FmtSetting {
                field: "alignment_numbers",
                default: |c| json!(c.alignment_numbers.setting_name()),
                json_type: "string",
                description: "How numbers stand under each other.",
                enum_values: &["auto", "left", "right", "decimal"],
                enum_descriptions: &[
                    "As most of the rows have them.",
                    "By their first character.",
                    "By their last digit.",
                    "By their decimal point.",
                ],
                ..FmtSetting::DEFAULT
            },
            FmtSetting {
                field: "alignment_headings",
                default: |c| json!(c.alignment_headings),
                json_type: "boolean",
                description: "Words of a comment above the rows move with the column they stand over.",
                ..FmtSetting::DEFAULT
            },
            FmtSetting {
                field: "alignment_comments",
                default: |c| json!(c.alignment_comments),
                json_type: "boolean",
                description: "Align the comments behind neighbouring commands.",
                ..FmtSetting::DEFAULT
            },
            FmtSetting {
                field: "alignment_continuations",
                default: |c| json!(c.alignment_continuations),
                json_type: "boolean",
                description: "Keep the lines of a command continued with `\\` where they are a table.",
                ..FmtSetting::DEFAULT
            },
        ],
    )
}

fn fmt_group_docstrings() -> (&'static str, Vec<FmtSetting>) {
    (
        "Formatting — Docstrings",
        vec![
            FmtSetting {
                field: "docstring_style",
                default: |c| json!(c.docstring_style.setting_name()),
                json_type: "string",
                description: "Where docstrings are placed relative to `proc` definitions. Set to `none` to leave existing docstrings as-is.",
                enum_values: &["preceding", "body", "none"],
                enum_descriptions: &[
                    "Comment block above the proc statement.",
                    "Comment block at the start of the proc body.",
                    "Do not generate or reformat docstrings.",
                ],
                ..FmtSetting::DEFAULT
            },
            FmtSetting {
                field: "docstring_tag_style",
                default: |c| json!(c.docstring_tag_style.setting_name()),
                json_type: "string",
                description: "Tag format used in docstrings for parameter and return documentation.",
                enum_values: &["doxygen", "plain", "none"],
                enum_descriptions: &[
                    "Doxygen-style tags: @param, @return, @brief.",
                    "Plain prose with an Arguments: section.",
                    "Leave tag format as-is.",
                ],
                ..FmtSetting::DEFAULT
            },
            FmtSetting {
                field: "docstring_decoration",
                default: |c| json!(c.docstring_decoration),
                json_type: "boolean",
                description: "Add decoration border lines (e.g. `# ......`) around docstrings.",
                ..FmtSetting::DEFAULT
            },
            FmtSetting {
                field: "docstring_decoration_char",
                default: |c| json!(c.docstring_decoration_char.to_string()),
                json_type: "string",
                description: "Character used for docstring decoration borders.",
                enum_values: &[".", "-", "=", "*", "~"],
                ..FmtSetting::DEFAULT
            },
            FmtSetting {
                field: "docstring_decoration_width",
                default: |c| json!(c.docstring_decoration_width),
                json_type: "integer",
                description: "Width of docstring decoration border lines.",
                minimum: Some(20),
                maximum: Some(120),
                ..FmtSetting::DEFAULT
            },
        ],
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;
    use std::fmt::Write as _;

    /// Drift guard: the committed manifest's `tclLsp.*` sections must equal what
    /// the registries render (and every other section round-trips untouched).
    #[test]
    fn the_catalogue_has_every_formatting_option() {
        use tcl_lsp_core::formatting::options::{OPTIONS, OptionScope, OptionValue};

        let config = FormatterConfig::default();
        let settings: Vec<FmtSetting> = formatter_catalogue()
            .into_iter()
            .flat_map(|(_, settings)| settings)
            .collect();
        let names: BTreeSet<&str> = settings.iter().map(|setting| setting.field).collect();
        let options = || {
            OPTIONS
                .iter()
                .filter(|option| option.scope != OptionScope::Block)
        };
        let listed: BTreeSet<&str> = options().map(|option| option.ini).collect();
        assert_eq!(names, listed);
        for option in options() {
            let setting = settings
                .iter()
                .find(|setting| setting.field == option.ini)
                .expect("named above");
            assert_eq!(snake_to_camel(option.ini), option.setting);
            assert_eq!((setting.default)(&config), (option.get)(&config));
            let (json_type, words, least, most) = match option.value {
                OptionValue::Integer(least, most) => {
                    let bound = |n: u64| i64::try_from(n).expect("a small bound");
                    ("integer", &[][..], Some(bound(least)), most.map(bound))
                }
                OptionValue::Boolean => ("boolean", &[][..], None, None),
                OptionValue::Choice(words) => ("string", words, None, None),
            };
            assert_eq!(setting.json_type, json_type, "{}", option.ini);
            assert_eq!(setting.enum_values, words, "{}", option.ini);
            assert_eq!(setting.minimum, least, "{}", option.ini);
            assert_eq!(setting.maximum, most, "{}", option.ini);
        }
    }

    #[test]
    fn committed_package_json_matches_generated() {
        let path = repo_root().join(PACKAGE_JSON);
        let current = std::fs::read_to_string(&path)
            .unwrap_or_else(|e| panic!("reading {}: {e}", path.display()));
        assert_eq!(
            current,
            rebuild().expect("rebuild"),
            "{PACKAGE_JSON} generated sections are stale — run `cargo xtask gen-vscode-package`"
        );
    }

    /// Every editor offers the encodings `tclLsp.sourceEncoding` accepts.
    #[test]
    fn source_encodings_match_the_declarable_ones() {
        let names: Vec<_> = std::iter::once("auto")
            .chain(tcl_lsp_core::source_decode::declarable())
            .collect();
        let read = |path: &str| std::fs::read_to_string(repo_root().join(path)).expect(path);
        let package: serde_json::Value = serde_json::from_str(&read(PACKAGE_JSON)).expect("JSON");
        let sections = package["contributes"]["configuration"].as_array();
        let setting = sections
            .expect("settings sections")
            .iter()
            .find_map(|section| section["properties"].get("tclLsp.sourceEncoding"))
            .expect("tclLsp.sourceEncoding");
        assert_eq!(setting["enum"], serde_json::json!(names));

        let kotlin = read(
            "editors/jetbrains/src/main/kotlin/com/tcllsp/jetbrains/settings/TclLspSettings.kt",
        );
        let list = kotlin
            .split_once("SOURCE_ENCODINGS = listOf(")
            .and_then(|(_, rest)| rest.split_once(')'))
            .expect("SOURCE_ENCODINGS")
            .0;
        let offered: Vec<_> = list.split('"').skip(1).step_by(2).collect();
        assert_eq!(offered, names);
    }

    #[test]
    fn committed_feature_defaults_match_generated() {
        let path = repo_root().join(FEATURE_DEFAULTS_TS);
        let current = std::fs::read_to_string(&path)
            .unwrap_or_else(|e| panic!("reading {}: {e}", path.display()));
        assert_eq!(
            current,
            feature_defaults_ts(),
            "{FEATURE_DEFAULTS_TS} is stale — run `cargo xtask gen-vscode-package`"
        );
    }

    /// The activation glob names **every** indexed extension, and does so
    /// case-insensitively — the two ways a hand-written glob could drift
    /// (missing an extension, or covering only one case).
    #[test]
    fn workspace_contains_event_covers_every_indexed_extension_in_any_case() {
        let event = workspace_contains_event();
        for ext in tcl_registry::dialects::TCL_SOURCE_EXTENSIONS {
            let mut folded = String::new();
            for c in ext.chars() {
                let _ = write!(
                    folded,
                    "[{}{}]",
                    c.to_ascii_lowercase(),
                    c.to_ascii_uppercase()
                );
            }
            assert!(
                event.contains(&folded),
                "activation glob omits {ext} (expected {folded}): {event}"
            );
        }
        assert!(event.starts_with("workspaceContains:**/*.{"));
    }

    /// A default projected from `FormatterConfig` is one of the choices the
    /// schema offers, so a renamed spelling fails here rather than in VS Code's
    /// settings editor.
    #[test]
    fn formatter_defaults_are_offered_choices() {
        let config = FormatterConfig::default();
        for (_, settings) in formatter_catalogue() {
            for s in settings {
                let default = (s.default)(&config);
                assert!(!default.is_null(), "{} has no default", s.field);
                if !s.enum_values.is_empty() {
                    assert!(
                        s.enum_values.iter().any(|v| default == *v),
                        "{} default {default} is not in {:?}",
                        s.field,
                        s.enum_values
                    );
                }
            }
        }
    }

    #[test]
    fn snake_to_camel_works() {
        assert_eq!(snake_to_camel("indent_size"), "indentSize");
        assert_eq!(
            snake_to_camel("max_consecutive_blank_lines"),
            "maxConsecutiveBlankLines"
        );
    }
}
