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

//! Generate the shared diagnostic category catalogue from `DiagCode`, package
//! identical copies for AI prompts and MCP, and render the prompt/skill files.
//!
//! The diagnostic → AI-category classification is `ai_category` override
//! (per-code) else the section's default category; the small metadata tables
//! (overrides, section→category, conversion labels, prefix rules) are carried
//! here — they are AI-generator-specific, not core-registry data. Emitted with
//! stock `serde_json` 2-space pretty-printing.
//!
//! The same gate holds the MCP KCS note's tool table to the `TOOLS` catalogue
//! in `rust/tcl-mcp/src/tools.rs`, the list `tools/list` serves: one row per
//! tool, and each row's arguments as the catalogue declares them. The
//! descriptions are authored, so a stale table is reported, not rewritten.

use std::collections::HashMap;
use std::fmt::Write as _;
use std::process::ExitCode;

use anyhow::{Context, Result};
use serde_json::{Value, json};
use tcl_core_types::{DiagCode, DocRow, OptCategory};
use tcl_dialect::model::{DEFAULT_ENVIRONMENT_ID, EnvironmentRegistry};

use crate::util::{repo_root, write_if_changed};

const DIAGNOSTICS_JSON: &str = "ai/shared/diagnostics.json";
/// The native MCP binary packages the same catalogue inside its crate. It is
/// generated from the identical content so category membership cannot drift.
const MCP_DIAGNOSTICS_JSON: &str = "rust/tcl-mcp/diagnostics.json";
/// The VS Code chat surfaces' dialect table, projected from the selectable
/// environments so `/help` and the status bar name every dialect the server
/// accepts.
const VSCODE_DIALECT_CATALOG: &str = "editors/vscode/src/chat/dialectCatalog.ts";

/// The MCP tool catalogue, and the KCS note whose tool table lists it.
const MCP_TOOLS_RS: &str = "rust/tcl-mcp/src/tools.rs";
const MCP_KCS_NOTE: &str = "docs/kcs/features/kcs-feature-mcp-server.md";
const MCP_KCS_TABLE_HEADER: &str = "| Tool | Description | Arguments |";

/// AI prompt/skill templates: `(template, output)` relative paths.
const AI_TEMPLATES: &[(&str, &str)] = &[
    ("ai/prompts/tcl_system.md.j2", "ai/prompts/tcl_system.md"),
    (
        "ai/prompts/irules_system.md.j2",
        "ai/prompts/irules_system.md",
    ),
    (
        "ai/prompts/tcl_system.md.j2",
        "ai/claude/skills/_prompts/tcl_system.md",
    ),
    (
        "ai/prompts/irules_system.md.j2",
        "ai/claude/skills/_prompts/irules_system.md",
    ),
    (
        "ai/claude/skills/tcl-optimise/SKILL.md.j2",
        "ai/claude/skills/tcl-optimise/SKILL.md",
    ),
    (
        "ai/claude/skills/irule-optimise/SKILL.md.j2",
        "ai/claude/skills/irule-optimise/SKILL.md",
    ),
];

/// AI categories in output order: `(key, label)`.
const CATEGORY_DEFS: &[(&str, &str)] = &[
    ("error", "Errors"),
    ("security", "Security"),
    ("taint", "Taint Analysis"),
    ("thread_safety", "Thread Safety"),
    ("control_flow", "Control Flow"),
    ("performance", "Performance"),
    ("style", "Style & Best Practice"),
    ("optimiser", "Optimiser"),
    ("irules", "iRules"),
    ("tk", "Tk GUI"),
];

/// Default AI category per diagnostic section (unmapped sections → `style`).
fn section_to_category(section: &str) -> &'static str {
    match section {
        "error" => "error",
        // `sslictcl` is explicit rather than falling through to the `style`
        // default: they are TLS-assurance findings.
        "security" | "irules_security" | "sslictcl" => "security",
        "shimmer" => "performance",
        "taint" => "taint",
        // `xc` is the iRule -> F5 Distributed Cloud translatability family;
        // it is an iRules finding, not a style lint.
        "irules" | "bigip" | "xc" => "irules",
        "irules_variable" => "thread_safety",
        // warning / variable / hint / tclpkg / tk → style (tk is overridden below).
        _ => "style",
    }
}

/// Per-code AI-category overrides.
fn ai_category_override(code: &str) -> Option<&'static str> {
    Some(match code {
        "W100" => "security",
        "W230" | "W231" | "W232" | "W233" | "W234" | "W240" | "W241" | "W242" | "IRULE1005"
        | "IRULE1006" | "IRULE1007" | "IRULE1008" | "IRULE1201" | "IRULE1202" => "control_flow",
        "W302" | "W304" | "IRULE2001" => "style",
        "IRULE2101" | "IRULE5001" => "performance",
        _ => return None,
    })
}

/// The convertible diagnostics in section-then-code order: `(code, label)`.
/// Mirrors `misc::conversion_for`.
const CONVERSION_MAP: &[(&str, &str)] = &[
    ("W100", "Unbraced expr -> braced expr"),
    ("W104", "String concat for lists -> lappend"),
    ("W110", "== / != for strings -> eq / ne"),
    ("W304", "Missing -- option terminator -> add --"),
    ("IRULE2001", "Deprecated matchclass -> class match"),
    ("IRULE5001", "Ungated log in hot event -> add debug gating"),
];

/// Build the `categories` array.
fn categories() -> Value {
    // Classify every user-configurable diagnostic.
    let mut by_cat: Vec<(&str, Vec<&str>)> = CATEGORY_DEFS
        .iter()
        .map(|(k, _)| (*k, Vec::new()))
        .collect();
    for c in DiagCode::ALL {
        if let DocRow::Diagnostic {
            section,
            internal: false,
            reserved: false,
            ..
        } = c.doc_row()
        {
            let cat = ai_category_override(c.as_str())
                .unwrap_or_else(|| section_to_category(section.as_str()));
            if let Some(entry) = by_cat.iter_mut().find(|(k, _)| *k == cat) {
                entry.1.push(c.as_str());
            }
        }
    }
    // `tk` is always exactly the three TK codes (they are internal, so not
    // picked up above).
    if let Some(entry) = by_cat.iter_mut().find(|(k, _)| *k == "tk") {
        entry.1 = vec!["TK1001", "TK1002", "TK1003"];
    }
    for (_, codes) in &mut by_cat {
        codes.sort_unstable();
    }

    Value::Array(
        CATEGORY_DEFS
            .iter()
            .map(|(key, label)| {
                let codes = by_cat
                    .iter()
                    .find(|(k, _)| k == key)
                    .map_or_default(|(_, v)| v.clone());
                json!({ "key": key, "label": label, "codes": codes })
            })
            .collect(),
    )
}

/// Render the full `diagnostics.json`.
fn diagnostics_json() -> String {
    let conversion_map: serde_json::Map<String, Value> = CONVERSION_MAP
        .iter()
        .map(|(c, l)| ((*c).to_owned(), json!(l)))
        .collect();
    let convertible: Vec<&str> = CONVERSION_MAP.iter().map(|(c, _)| *c).collect();

    let root = json!({
        "categories": categories(),
        "convertible_codes": convertible,
        "conversion_map": Value::Object(conversion_map),
        "prefix_rules": [
            { "prefix": "E", "category": "error" },
            { "prefix": "O", "category": "optimiser" },
            { "prefix": "S", "category": "performance" },
            { "prefix": "IRULE", "category": "irules" },
            { "prefix": "TK", "category": "tk" },
        ],
        "default_category": "style",
        "review_categories": ["security", "taint", "thread_safety"],
        "irules_event_pattern": r"^\s*when\s+([A-Z][A-Z0-9_]{2,})\b",
        "irules_event_boundary_owner": "tcl-syntax::event_handler::{event_handlers,event_handlers_with_head_predicate,script_commands} parses supplied script regions; tcl-registry::events::top_level_when_handlers_with_registry_and_head_resolver resolves each top-level head at its document offset before handler acceptance; F5 iRules permits `when` only at top level, and disabled interp/rename/namespace commands never create identity facts; never scan handler text locally",
    });
    serde_json::to_string_pretty(&root).expect("serialise diagnostics.json") + "\n"
}

// AI prompt / skill templates

/// Non-internal diagnostics in `sections` (each section's codes sorted by code,
/// sections concatenated in order) as `(code, desc)` with the trailing `.`
/// stripped from the description.
fn section_list(sections: &[&str]) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for &sec in sections {
        let mut rows: Vec<(&str, &str)> = DiagCode::ALL
            .iter()
            .filter_map(|c| match c.doc_row() {
                DocRow::Diagnostic {
                    section,
                    internal: false,
                    reserved: false,
                    description,
                    ..
                } if section.as_str() == sec => Some((c.as_str(), description)),
                _ => None,
            })
            .collect();
        rows.sort_unstable_by_key(|(code, _)| *code);
        out.extend(
            rows.into_iter()
                .map(|(c, d)| (c.to_owned(), d.trim_end_matches('.').to_owned())),
        );
    }
    out
}

/// The optimisations list `(code, desc)` by code.
fn optimisations_list() -> Vec<(String, String)> {
    let mut opts: Vec<(&str, &str)> = DiagCode::ALL
        .iter()
        .filter_map(|c| match c.doc_row() {
            DocRow::Optimisation { description, .. } => Some((c.as_str(), description)),
            DocRow::Diagnostic { .. } => None,
        })
        .collect();
    opts.sort_unstable_by_key(|(code, _)| *code);
    opts.into_iter()
        .map(|(c, d)| (c.to_owned(), d.trim_end_matches('.').to_owned()))
        .collect()
}

/// Comma-joined sorted optimisation codes in `cat` (the `{{ opt_* }}` vars).
fn opt_codes(cat: OptCategory) -> String {
    let mut codes: Vec<&str> = DiagCode::ALL
        .iter()
        .filter_map(|c| match c.doc_row() {
            DocRow::Optimisation { category, .. } if category == cat => Some(c.as_str()),
            _ => None,
        })
        .collect();
    codes.sort_unstable();
    codes.join(", ")
}

/// The template variables: named diagnostic lists + scalar `opt_*` strings.
struct AiContext {
    lists: Vec<(&'static str, Vec<(String, String)>)>,
    scalars: Vec<(&'static str, String)>,
}

fn ai_context() -> AiContext {
    AiContext {
        lists: vec![
            ("errors", section_list(&["error"])),
            ("style", section_list(&["warning", "variable", "hint"])),
            ("security", section_list(&["security"])),
            ("shimmer", section_list(&["shimmer"])),
            ("taint", section_list(&["taint"])),
            ("irules", section_list(&["irules", "bigip"])),
            ("irules_security", section_list(&["irules_security"])),
            ("irules_variable", section_list(&["irules_variable"])),
            ("optimisations", optimisations_list()),
        ],
        scalars: vec![
            ("opt_readability", opt_codes(OptCategory::Readability)),
            (
                "opt_constant_folding",
                opt_codes(OptCategory::ConstantFolding),
            ),
            ("opt_pattern", opt_codes(OptCategory::Pattern)),
            ("opt_dce", opt_codes(OptCategory::Dce)),
            ("opt_code_motion", opt_codes(OptCategory::CodeMotion)),
            ("opt_recursion", opt_codes(OptCategory::Recursion)),
            ("irules_vendor_surface", irules_vendor_surface()),
        ],
    }
}

/// The modelled F5 iRules command surface, summarised from the registry
/// (`ResolvedContext::vendor_command_surface` — dialect-profile model §5.4)
/// so the prompt's picture of the surface regenerates with the data instead
/// of drifting as hand-written prose: total command count plus the largest
/// `NS::` namespaces.
fn irules_vendor_surface() -> String {
    // The dialect name, the store, and the summary all resolve through the
    // one ingress seam (`crate::environment`): the environment's document
    // context answers the vendor-bit summary the retired
    // `ProfileQueries::vendor_surface` did, pinned equal to it for every
    // catalogue profile over that profile's own generation
    // (`ResolvedContext`'s `vendor_surface_matches_the_profile_query`).
    let registry = crate::environment::store_for_dialect("f5-irules");
    let Some(surface) =
        crate::environment::context_for_dialect("f5-irules").vendor_command_surface(registry)
    else {
        return String::new();
    };
    let top: Vec<String> = surface
        .namespaces
        .iter()
        .filter(|(ns, _)| !ns.is_empty())
        .take(12)
        .map(|(ns, n)| format!("{ns}:: ({n})"))
        .collect();
    format!(
        "{} modelled commands; largest namespaces: {}",
        surface.command_count,
        top.join(", ")
    )
}

/// Render one inline `{% for c in NAME %}BODY{% endfor %}` region against
/// `list`. BODY is `{{ c.code }} ({{ c.desc }})` with a
/// `{% if not loop.last %}SEP{% endif %}` separator — the only loop shape the
/// AI templates use.
fn render_loop(body: &str, list: &[(String, String)]) -> String {
    // Split the separator out of the body.
    let (item_tmpl, sep) = match body.split_once("{% if not loop.last %}") {
        Some((item, rest)) => (item, rest.strip_suffix("{% endif %}").unwrap_or(rest)),
        None => (body, ""),
    };
    let n = list.len();
    let mut out = String::new();
    for (i, (code, desc)) in list.iter().enumerate() {
        out.push_str(
            &item_tmpl
                .replace("{{ c.code }}", code)
                .replace("{{ c.desc }}", desc),
        );
        if i + 1 < n {
            out.push_str(sep);
        }
    }
    out
}

/// If the byte at `pos` in `s` is a newline, return `pos + 1` (so the caller
/// consumes it) — the `trim_blocks` rule that drops the newline right after a
/// block/comment tag.
fn trim_block_newline(s: &str, pos: usize) -> usize {
    if s.as_bytes().get(pos) == Some(&b'\n') {
        pos + 1
    } else {
        pos
    }
}

/// Render a `.j2` template against the AI context (the minimal Jinja subset the
/// AI templates use: `{# comment #}`, inline `{% for %}` loops, and
/// `{{ opt_* }}` substitution — with `trim_blocks` newline stripping).
fn render_template(template: &str, ctx: &AiContext) -> String {
    let mut out = template.to_owned();
    // Strip `{# … #}` comments (+ the trailing newline, `trim_blocks`).
    while let Some(start) = out.find("{#") {
        let close = out[start..].find("#}").expect("comment closes") + start + 2;
        let end = trim_block_newline(&out, close);
        out.replace_range(start..end, "");
    }
    // Expand each `{% for c in NAME %}…{% endfor %}` (non-nested, inline).
    while let Some(for_start) = out.find("{% for c in ") {
        let head_end = out[for_start..].find("%}").expect("for tag closes") + for_start + 2;
        let name = out[for_start + "{% for c in ".len()..head_end - 2]
            .trim()
            .to_owned();
        let end_tag = "{% endfor %}";
        let body_end = out[head_end..].find(end_tag).expect("endfor") + head_end;
        let body = out[head_end..body_end].to_owned();
        let list = ctx
            .lists
            .iter()
            .find(|(n, _)| *n == name)
            .map_or(&[][..], |(_, l)| l.as_slice());
        let rendered = render_loop(&body, list);
        let after = trim_block_newline(&out, body_end + end_tag.len());
        out.replace_range(for_start..after, &rendered);
    }
    // Scalar `{{ opt_* }}` substitutions.
    for (name, value) in &ctx.scalars {
        out = out.replace(&format!("{{{{ {name} }}}}"), value);
    }
    out
}

// Dialect catalogue projections

/// The print width the extension's Prettier configuration formats to.
const TS_PRINT_WIDTH: usize = 100;

/// `text` as a double-quoted TypeScript string literal.
fn ts_string(text: &str) -> String {
    format!("\"{}\"", text.replace('\\', "\\\\").replace('"', "\\\""))
}

/// The VS Code dialect table: canonical name, display label, compact label,
/// kind, one-line description, and the file extensions the environment owns —
/// one row per selectable environment, in selectable order.
fn vscode_dialect_catalog() -> String {
    let mut rows = String::new();
    for environment in EnvironmentRegistry::compiled_selectable() {
        let extensions: Vec<String> = environment
            .server_detection
            .file_extensions
            .iter()
            .map(|claim| ts_string(&claim.extension))
            .collect();
        // Every row is emitted expanded: Prettier keeps an object literal
        // expanded when its first key starts on a new line, so the committed
        // file is formatted whatever the row's width.
        let _ = writeln!(rows, "  {{");
        for (key, literal) in [
            ("name", ts_string(environment.id.as_str())),
            ("label", ts_string(&environment.display_name)),
            ("shortLabel", ts_string(&environment.short_name)),
            ("kind", ts_string(environment.kind.word())),
            ("description", ts_string(&environment.description())),
            ("extensions", format!("[{}]", extensions.join(", "))),
        ] {
            let line = format!("    {key}: {literal},");
            // Prettier moves a value that overflows its print width onto the
            // next line; a string cannot be broken any other way.
            if line.chars().count() > TS_PRINT_WIDTH {
                let _ = writeln!(rows, "    {key}:\n      {literal},");
            } else {
                let _ = writeln!(rows, "{line}");
            }
        }
        let _ = writeln!(rows, "  }},");
    }
    format!(
        r#"{LICENSE_HEADER}
/**
 * Every dialect the server accepts, projected from the selectable
 * environments of `tcl_dialect::model::EnvironmentRegistry`.
 *
 * Generated by `cargo xtask gen-ai-diagnostics` — edit the environment
 * registry, not this file. It is the offline copy of what the server's
 * `tcl-lsp.listDialects` command answers, for a host with no running server
 * (the browser entry before its worker has started, the chat help text), and
 * the fallback the status bar reads until the server has said which dialect a
 * document is analysed under. Kept free of `vscode` imports (the
 * `../languageIds` pattern) so chat modules and their unit tests can name
 * dialects without the language client.
 */

/** `language`: the thing written is this language. `packages`: a Tcl release with library packages loaded. */
export type DialectKind = "language" | "packages";

export interface DialectEntry {{
  /** Canonical dialect name — the string the server and `set_dialect` take. */
  readonly name: string;
  /** Human-facing display name. */
  readonly label: string;
  /** Compact name for the status bar. */
  readonly shortLabel: string;
  /** The group a picker files the dialect under. */
  readonly kind: DialectKind;
  /** One line saying what the dialect is: its name, or a Tcl release plus packages. */
  readonly description: string;
  /** File extensions this dialect owns, without the leading dot. */
  readonly extensions: readonly string[];
}}

export const DIALECT_CATALOG: readonly DialectEntry[] = [
{rows}];

/** Canonical dialect name to display label. */
export const DIALECT_LABELS: Readonly<Record<string, string>> = Object.fromEntries(
  DIALECT_CATALOG.map((dialect) => [dialect.name, dialect.label]),
);

/** The dialect a document is analysed under when nothing selects another. */
export const DEFAULT_DIALECT = "{DEFAULT_ENVIRONMENT_ID}";
"#
    )
}

/// The AGPL header every source file in the tree carries.
const LICENSE_HEADER: &str = "\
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
";

/// Every AI artifact: `(relative-path, content)`.
fn artifacts() -> Result<Vec<(String, String)>> {
    let diagnostic_catalogue = diagnostics_json();
    let mut out = vec![
        (DIAGNOSTICS_JSON.to_owned(), diagnostic_catalogue.clone()),
        (MCP_DIAGNOSTICS_JSON.to_owned(), diagnostic_catalogue),
        (VSCODE_DIALECT_CATALOG.to_owned(), vscode_dialect_catalog()),
    ];
    let ctx = ai_context();
    for (tmpl, output) in AI_TEMPLATES {
        let tpath = repo_root().join(tmpl);
        let template = std::fs::read_to_string(&tpath)
            .with_context(|| format!("reading {}", tpath.display()))?;
        out.push(((*output).to_owned(), render_template(&template, &ctx)));
    }
    Ok(out)
}

/// One catalogue tool: its name and its arguments cell, each argument
/// backquoted in declaration order and a required one suffixed `*`.
#[derive(Debug, PartialEq, Eq)]
struct McpTool {
    name: String,
    arguments: String,
}

fn string_literal(expr: &syn::Expr) -> Option<String> {
    match expr {
        syn::Expr::Lit(syn::ExprLit {
            lit: syn::Lit::Str(text),
            ..
        }) => Some(text.value()),
        _ => None,
    }
}

fn array_elements(expr: &syn::Expr) -> Option<Vec<&syn::Expr>> {
    match expr {
        syn::Expr::Reference(reference) => array_elements(&reference.expr),
        syn::Expr::Array(array) => Some(array.elems.iter().collect()),
        _ => None,
    }
}

/// The tools `TOOLS` in `tools.rs` declares, in catalogue order. A name or
/// argument is a string literal or a module-level constant naming one; any
/// other shape is an error, so the gate never silently skips a tool.
fn mcp_catalogue(source: &str) -> Result<Vec<McpTool>> {
    let file = syn::parse_file(source).context("parsing the MCP tool catalogue")?;
    let consts: HashMap<String, &syn::Expr> = file
        .items
        .iter()
        .filter_map(|item| match item {
            syn::Item::Const(item) => Some((item.ident.to_string(), &*item.expr)),
            _ => None,
        })
        .collect();
    let text = |expr: &syn::Expr| -> Option<String> {
        string_literal(expr).or_else(|| match expr {
            syn::Expr::Path(path) => {
                string_literal(consts.get(&path.path.get_ident()?.to_string())?)
            }
            _ => None,
        })
    };
    let param_name = |expr: &syn::Expr| -> Option<String> {
        let tuple = match expr {
            syn::Expr::Path(path) => *consts.get(&path.path.get_ident()?.to_string())?,
            other => other,
        };
        match tuple {
            syn::Expr::Tuple(tuple) => text(tuple.elems.first()?),
            _ => None,
        }
    };
    let tools = consts
        .get("TOOLS")
        .and_then(|expr| array_elements(expr))
        .context("tools.rs has no `const TOOLS: &[ToolDef] = &[…]`")?;
    tools
        .into_iter()
        .map(|tool| {
            let syn::Expr::Struct(tool) = tool else {
                anyhow::bail!("a TOOLS entry is not a `ToolDef {{ … }}` literal");
            };
            let field = |name: &str| {
                tool.fields
                    .iter()
                    .find(
                        |field| matches!(&field.member, syn::Member::Named(ident) if ident == name),
                    )
                    .map(|field| &field.expr)
                    .with_context(|| format!("a ToolDef has no `{name}` field"))
            };
            let name = text(field("name")?).context("a ToolDef name is not a string")?;
            let required = array_elements(field("required")?)
                .with_context(|| format!("{name}: `required` is not an array"))?
                .into_iter()
                .map(|expr| {
                    text(expr).with_context(|| format!("{name}: a required name is not a string"))
                })
                .collect::<Result<Vec<_>>>()?;
            let params = array_elements(field("params")?)
                .with_context(|| format!("{name}: `params` is not an array"))?
                .into_iter()
                .map(|expr| {
                    param_name(expr)
                        .with_context(|| format!("{name}: a parameter has no resolvable name"))
                })
                .collect::<Result<Vec<_>>>()?;
            if let Some(missing) = required.iter().find(|argument| !params.contains(argument)) {
                anyhow::bail!("{name}: required `{missing}` is not one of its params");
            }
            let arguments = params
                .iter()
                .map(|argument| {
                    let marker = if required.contains(argument) { "*" } else { "" };
                    format!("`{argument}`{marker}")
                })
                .collect::<Vec<_>>()
                .join(", ");
            Ok(McpTool { name, arguments })
        })
        .collect()
}

/// The note's tool table: whether its header is [`MCP_KCS_TABLE_HEADER`],
/// and its rows, up to the first line that is not a table row. A row without
/// an arguments cell reads as declaring none.
fn mcp_kcs_table(note: &str) -> Result<(bool, Vec<McpTool>)> {
    let mut lines = note
        .lines()
        .skip_while(|line| !line.starts_with("| Tool | Description |"));
    let header = lines
        .next()
        .with_context(|| format!("{MCP_KCS_NOTE} has no `| Tool | Description |` table"))?;
    let rows = lines
        .skip(1)
        .take_while(|line| line.starts_with('|'))
        .map(|line| {
            let cells: Vec<&str> = line
                .trim()
                .trim_matches('|')
                .split(" | ")
                .map(str::trim)
                .collect();
            let (name, arguments) = match cells[..] {
                [name, _] => (name, ""),
                [name, _, arguments] => (name, arguments),
                _ => anyhow::bail!("{MCP_KCS_NOTE}: tool row is not three cells: {line}"),
            };
            let name = name
                .strip_prefix('`')
                .and_then(|name| name.strip_suffix('`'))
                .with_context(|| format!("{MCP_KCS_NOTE}: tool name is not backquoted: {line}"))?;
            Ok(McpTool {
                name: name.to_owned(),
                arguments: arguments.to_owned(),
            })
        })
        .collect::<Result<_>>()?;
    Ok((header.trim_end() == MCP_KCS_TABLE_HEADER, rows))
}

/// Every way the note's table differs from the catalogue.
fn mcp_tool_table_drift(catalogue: &[McpTool], table: &[McpTool]) -> Vec<String> {
    let shown = |arguments: &str| {
        if arguments.is_empty() {
            "none".to_owned()
        } else {
            arguments.to_owned()
        }
    };
    let mut drift = Vec::new();
    let mut seen = HashMap::new();
    for row in table {
        if seen.insert(row.name.as_str(), row).is_some() {
            drift.push(format!("`{}` has more than one row", row.name));
        }
    }
    for tool in catalogue {
        match seen.remove(tool.name.as_str()) {
            None => drift.push(format!(
                "`{}` has no row; its arguments are {}",
                tool.name,
                shown(&tool.arguments)
            )),
            Some(row) if row.arguments != tool.arguments => drift.push(format!(
                "`{}` lists arguments {}; the catalogue declares {}",
                tool.name,
                shown(&row.arguments),
                shown(&tool.arguments)
            )),
            Some(_) => {}
        }
    }
    let mut extra: Vec<&str> = seen.into_keys().collect();
    extra.sort_unstable();
    drift.extend(
        extra
            .into_iter()
            .map(|name| format!("`{name}` is not in the catalogue")),
    );
    drift
}

fn mcp_kcs_drift() -> Result<Vec<String>> {
    let read = |rel: &str| {
        let path = repo_root().join(rel);
        std::fs::read_to_string(&path).with_context(|| format!("reading {}", path.display()))
    };
    let (header, table) = mcp_kcs_table(&read(MCP_KCS_NOTE)?)?;
    let mut drift = mcp_tool_table_drift(&mcp_catalogue(&read(MCP_TOOLS_RS)?)?, &table);
    if !header {
        drift.insert(
            0,
            format!("the table header is not `{MCP_KCS_TABLE_HEADER}`"),
        );
    }
    Ok(drift)
}

/// Write (or, with `check`, verify) the shared catalogues and prompt/skill files.
pub fn run(check: bool) -> Result<ExitCode> {
    let root = repo_root();
    let mut drift = Vec::new();
    for (rel, content) in artifacts()? {
        let path = root.join(&rel);
        if check {
            let current = std::fs::read_to_string(&path)
                .with_context(|| format!("reading {}", path.display()))?;
            if current != content {
                drift.push(rel);
            }
        } else if write_if_changed(&path, &content)? {
            eprintln!("wrote {rel}");
        }
    }
    if check && !drift.is_empty() {
        eprintln!(
            "{} generated diagnostic/prompt file(s) are stale — run `cargo xtask gen-ai-diagnostics`:",
            drift.len()
        );
        for rel in &drift {
            eprintln!("  - {rel}");
        }
        return Ok(ExitCode::from(1));
    }
    let tool_drift = mcp_kcs_drift()?;
    if !tool_drift.is_empty() {
        eprintln!(
            "{MCP_KCS_NOTE}'s tool table has drifted from {MCP_TOOLS_RS}'s TOOLS — edit the note:"
        );
        for line in &tool_drift {
            eprintln!("  - {line}");
        }
        return Ok(ExitCode::from(1));
    }
    if check {
        eprintln!(
            "OK: MCP/AI diagnostic catalogues, prompt files and the MCP KCS tool table are in sync."
        );
    }
    Ok(ExitCode::SUCCESS)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn committed_catalogues_and_prompt_files_match_generated() {
        for (rel, content) in artifacts().expect("build AI artifacts") {
            let current = std::fs::read_to_string(repo_root().join(&rel))
                .unwrap_or_else(|e| panic!("reading {rel}: {e}"));
            assert_eq!(
                current, content,
                "{rel} is stale — run `cargo xtask gen-ai-diagnostics`"
            );
        }
    }

    #[test]
    fn claude_prompt_copies_match_canonical_prompts() {
        let artifacts = artifacts().expect("build AI artifacts");
        for (canonical_path, copy_path) in [
            (
                "ai/prompts/tcl_system.md",
                "ai/claude/skills/_prompts/tcl_system.md",
            ),
            (
                "ai/prompts/irules_system.md",
                "ai/claude/skills/_prompts/irules_system.md",
            ),
        ] {
            let canonical = artifacts
                .iter()
                .find(|(path, _)| path == canonical_path)
                .map(|(_, content)| content)
                .expect("canonical prompt artifact");
            let copy = artifacts
                .iter()
                .find(|(path, _)| path == copy_path)
                .map(|(_, content)| content)
                .expect("Claude prompt-copy artifact");
            assert_eq!(copy, canonical, "{copy_path} must match {canonical_path}");
        }
    }

    #[test]
    fn mcp_kcs_tool_table_matches_the_catalogue() {
        assert_eq!(
            mcp_kcs_drift().expect("read the MCP catalogue and note"),
            Vec::<String>::new()
        );
    }

    #[test]
    fn mcp_catalogue_resolves_constant_names_and_parameters() {
        let source = r#"
            const NAMED_TOOL: &str = "named";
            const KEY_PARAM: &str = "key";
            const SRC: Param = ("source", "string", "Source");
            const KEY: Param = (KEY_PARAM, "string", "Key");
            const TOOLS: &[ToolDef] = &[
                #[cfg(not(target_family = "wasm"))]
                ToolDef { name: "bare", description: "d", params: &[], required: &[], handler: h },
                ToolDef {
                    name: NAMED_TOOL,
                    description: "d",
                    params: &[SRC, KEY, ("limit", "integer", "Limit")],
                    required: &["source", KEY_PARAM],
                    handler: h,
                },
            ];
        "#;
        assert_eq!(
            mcp_catalogue(source).expect("parse"),
            [
                McpTool {
                    name: "bare".into(),
                    arguments: String::new()
                },
                McpTool {
                    name: "named".into(),
                    arguments: "`source`*, `key`*, `limit`".into()
                },
            ]
        );
        assert!(mcp_catalogue("const TOOLS: &[ToolDef] = &[ToolDef { name: other() }];").is_err());
        let typo = r#"const TOOLS: &[ToolDef] = &[ToolDef {
            name: "t", params: &[("source", "string", "s")], required: &["sourc"], handler: h,
        }];"#;
        assert!(mcp_catalogue(typo).is_err());
    }

    #[test]
    fn mcp_tool_table_drift_names_missing_extra_duplicate_and_stale_rows() {
        let tool = |name: &str, arguments: &str| McpTool {
            name: name.into(),
            arguments: arguments.into(),
        };
        let note =
            "| Tool | Description |\n|---|---|\n| `kept` | K |\n| `gone` | G \\| H |\n\nAfter.\n";
        let (header, table) = mcp_kcs_table(note).expect("table");
        assert!(!header);
        assert_eq!(table, [tool("kept", ""), tool("gone", "")]);
        let catalogue = [tool("kept", "`source`*"), tool("new", "")];
        let duplicated = [tool("new", ""), tool("new", "")];
        assert_eq!(
            mcp_tool_table_drift(&catalogue, &table),
            [
                "`kept` lists arguments none; the catalogue declares `source`*",
                "`new` has no row; its arguments are none",
                "`gone` is not in the catalogue",
            ]
        );
        assert_eq!(
            mcp_tool_table_drift(&catalogue[1..], &duplicated),
            ["`new` has more than one row"]
        );
    }

    #[test]
    fn render_loop_joins_with_separator() {
        let list = vec![
            ("E001".to_owned(), "a".to_owned()),
            ("E002".to_owned(), "b".to_owned()),
        ];
        let body = "{{ c.code }} ({{ c.desc }}){% if not loop.last %}, {% endif %}";
        assert_eq!(render_loop(body, &list), "E001 (a), E002 (b)");
    }
}
