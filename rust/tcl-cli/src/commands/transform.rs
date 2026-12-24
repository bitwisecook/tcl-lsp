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

//! Source-transformation verbs: `format`, `minify`, `unminify-error`.
//!
//! Drive Tcl formatting and minification for native CLI inputs.

use std::path::Path;

use anyhow::Context;
use tcl_cli_support::minify::minify_with_profile;
use tcl_cli_support::optimise::optimise_under_policy_at;
use tcl_cli_support::{
    OutputTarget, combine_sources, combine_texts, combined_effective_dialect, registry_for_dialect,
    write_highlighted_output, write_text_output,
};
use tcl_ide_format::formatting::{FormatterConfig, IndentStyle};
use tcl_ide_format::minify::{
    MinifyOptions as CoreMinifyOptions, MinifyTier as CoreMinifyTier, SymbolMap,
    remap_line_references, unminify_error,
};
use tcl_optimiser::profiles::OptimisationProfile;

use crate::cli::{ColourArgs, InputArgs};
use crate::commands::policy::{ConfigLayers, invocation_layer};

/// Default tab-expansion width used on stdout (the CLI default).
const DEFAULT_TAB_WIDTH: usize = 4;

/// The `tcl format` formatter configuration for `dialect`, with the CLI's
/// style overrides applied.
///
/// The resolved dialect is the formatter's whole dialect story:
/// its lexer grammar (so, e.g., an iRule's `}{` parses as two words and is
/// re-emitted as `} {`), the release its rewrite candidates are filtered
/// against, and the forward range those rewrites must stay correct across all
/// come from this one profile. `--dialect` names it; otherwise it is the
/// documents' detected dialect.
fn format_config(
    dialect: &str,
    indent_size: Option<usize>,
    indent_style: Option<&str>,
    max_line_length: Option<usize>,
) -> FormatterConfig {
    let mut config =
        FormatterConfig::for_profile(tcl_cli_support::environment::profile_for_dialect(dialect));
    if let Some(size) = indent_size {
        config.indent_size = size;
    }
    if let Some(style) = indent_style {
        config.indent_style = if style == "tabs" {
            IndentStyle::Tabs
        } else {
            IndentStyle::Spaces
        };
    }
    if let Some(max) = max_line_length {
        config.max_line_length = max;
    }
    config
}

/// `tcl format` — pretty-print each input with canonical style rules.
///
/// Each document retains its own resolved source input and command advice.
/// Joining the output does not share declarations or aliases across inputs.
pub fn run_format(
    input: &InputArgs,
    indent_size: Option<usize>,
    indent_style: Option<&str>,
    max_line_length: Option<usize>,
    colour: &ColourArgs,
) -> anyhow::Result<u8> {
    let documents = input.read_documents()?;
    for document in &documents {
        document.require_faithful_source()?;
    }
    let dialect = combined_effective_dialect(&documents, input.dialect_profile()?);
    // Each input keeps its own command table and source ingress. Joined output
    // does not let a rename or declaration in one input govern another.
    let formatted = documents
        .iter()
        .map(|document| {
            let profile = document.effective_dialect(input.dialect_profile()?);
            let registry = registry_for_dialect(profile.name);
            let config = format_config(profile.name, indent_size, indent_style, max_line_length);
            Ok(tcl_ide_format::formatting::format_tcl(
                &document.source,
                &config,
                registry.facts(),
                tcl_cli_support::environment::analyse_with_input,
            ))
        })
        .collect::<anyhow::Result<Vec<_>>>()?
        .join("\n");

    let target = OutputTarget::from_arg(input.output.as_deref());
    let use_colour = tcl_cli_support::resolve_use_colour(colour.colour, colour.no_colour, &target);
    write_source_output(&target, &formatted, use_colour, dialect, input)?;
    Ok(0)
}

/// Write rewritten Tcl: highlighted for a terminal, otherwise as bytes in the
/// declared script encoding, so text the rewrite left alone keeps its bytes.
fn write_source_output(
    target: &OutputTarget,
    text: &str,
    use_colour: bool,
    dialect: &'static tcl_dialect::DialectProfile,
    input: &InputArgs,
) -> anyhow::Result<()> {
    // A newline follows the text on stdout.
    let closed;
    let text = if target.is_stdout() {
        closed = tcl_ide_format::formatting::close_final_backslash(text);
        &*closed
    } else {
        text
    };
    let encoding = input.script_encoding();
    let declared_bytes = matches!(
        encoding,
        tcl_cmd_core::encoding::ScriptEncoding::Declared(declared)
            if declared != tcl_source_store::source_decode::SCRIPT_UTF8
    );
    if use_colour || !declared_bytes {
        write_highlighted_output(target, text, use_colour, DEFAULT_TAB_WIDTH, dialect)?;
        return Ok(());
    }
    let mut bytes = tcl_cli_support::encode_source_output(text, encoding)?;
    if target.is_stdout() && !bytes.is_empty() && !bytes.ends_with(b"\n") {
        bytes.push(b'\n');
    }
    tcl_cli_support::write_binary_output(target, &bytes)?;
    Ok(())
}

/// `tcl opt` — run the optimiser and emit rewritten Tcl.
///
/// Profile semantics: `full` (the default when nothing names a profile) is a
/// single pass; only `aggressive` runs multi-pass to a fixpoint (max 5
/// iterations).
///
/// Each input is analysed separately with its own dialect, directives and
/// policy, so rewrites do not assume a shared scope across files. The rewritten
/// inputs are joined into one output script. To optimise several files as one
/// unit, concatenate them before passing them to this verb.
///
/// A rewrite is a finding like any other (`docs/design/compiler/diagnostic-policy.md`
/// § Adapters): only the rewrites the document's policy shows are applied,
/// so a `# noqa` on the command, a file-wide `# tcl-lsp: disable=*`, a code
/// the profile or a configuration layer turned off, mean to a rewrite what
/// they mean to a squiggle. `--disable` and `--enable` are the verb's
/// invocation layer; the global `config.ini` and each input file's own
/// project `.tcl-lsp.ini` are the others. `--profile` is not a layer: named,
/// it is the profile in force over both files, and omitted, the project
/// file's `[optimiser] profile`, then the global file's, then `full` — the
/// profile is a request parameter with a project default
/// (`docs/design/compiler/diagnostic-policy.md` § Configuration). The profile
/// in force decides the passes as well as the categories.
pub fn run_opt(
    input: &InputArgs,
    profile: Option<&str>,
    disable: &[String],
    enable: &[String],
    colour: &ColourArgs,
) -> anyhow::Result<u8> {
    let documents = input.read_documents()?;
    for document in &documents {
        document.require_faithful_source()?;
    }
    let explicit_dialect = input.dialect_profile()?;

    let requested = profile.map(OptimisationProfile::parse);
    let layers = ConfigLayers::new(invocation_layer(disable, enable, "optimiser"));

    let target = OutputTarget::from_arg(input.output.as_deref());
    // Keep file labels in the trailing rewrite summary so a leading shebang
    // remains at byte zero in the joined output.
    let multi_file = documents.len() > 1;
    let mut sections: Vec<String> = Vec::with_capacity(documents.len());
    let mut per_file: Vec<(String, Vec<String>)> = Vec::with_capacity(documents.len());
    let mut total_rewrites = 0usize;

    for document in &documents {
        let dialect = document.effective_dialect(explicit_dialect);
        let registry = registry_for_dialect(dialect.name);
        let source = document.analysis_source();
        let policy = layers
            .builder_for(document.path.as_deref())
            .requested_profile(requested)
            .default_profile(OptimisationProfile::Full)
            .dialect(dialect, tcl_ide_sslictcl::FINDING_SOURCES)
            .build();

        // Profile spec (`profile_spec`): only `aggressive` is multi-pass (max 5
        // iters); every other profile (including `full`) is a single pass.
        // Every pass applies only the rewrites the policy shows.
        let overlay = tcl_cli_support::spec_pack_key(dialect.name);
        let context = tcl_registry::model::resolve_environment(dialect.name)
            .context_registry(&tcl_registry::model::KeyedVersions::default(), overlay)
            .context("resolve optimiser analysis context")?
            .with_command_store(std::sync::Arc::clone(&registry));
        let analysis_input = tcl_model::input::ResolvedAnalysisInput::new(
            dialect,
            dialect,
            std::sync::Arc::new(context),
            tcl_lexer::LexerConfig::for_file_grammar(dialect.grammar),
        )
        .with_script_encoding(document.decode.encoding);
        // The file's stub sidecar declares commands for the optimiser as it
        // does for `tcl diag` (#2366).
        let file_path = document.path.as_deref().map(|p| p.display().to_string());
        let out = optimise_under_policy_at(
            &source,
            file_path.as_deref(),
            (registry.facts(), Some(&analysis_input)),
            policy.optimiser.profile.max_iterations(),
            &policy,
        );
        if !out.applied.is_empty() && document.dialect_is_assumed(explicit_dialect) {
            // A rewrite is a proof under the release it was made for. An
            // unstated document is read as `tcl8.6`, and a numeral such as
            // `1_000`, `0d19` or `0b101` reads differently under Tcl 9.
            tcl_cli_support::errln!(
                "note: {}: no dialect stated or detected; optimised as {} — rewrites may not hold under other releases (pass --dialect or add `# tcl-dialect:`)",
                document.label,
                dialect.name
            );
        }
        total_rewrites += out.applied.len();
        per_file.push((
            document.label.clone(),
            out.applied
                .iter()
                .map(|o| format!("# {}  {}", o.code, one_comment_line(&o.message)))
                .collect(),
        ));
        sections.push(tcl_ide_format::formatting::close_final_backslash(&out.text).into_owned());
    }

    // Preserve a single input's trailing newlines without joining.
    let mut rendered = if multi_file {
        combine_texts(sections.iter().map(String::as_str))
    } else {
        sections.into_iter().next().unwrap_or_default()
    };

    // On stdout a comment block summarising the rewrites *applied* is
    // appended. With several inputs each file's rewrites are listed under its
    // own `# file:` line, inside the comment block.
    if target.is_stdout() && total_rewrites > 0 {
        let mut lines = vec![
            "\n\n# -------------".to_owned(),
            format!("# optimised: {total_rewrites} rewrite(s)"),
        ];
        for (label, entries) in &per_file {
            if entries.is_empty() {
                continue;
            }
            if multi_file {
                lines.push(format!("# file: {label}"));
            }
            lines.extend(entries.iter().cloned());
        }
        rendered = format!(
            "{}\n{}\n",
            rendered.trim_end_matches('\n'),
            lines.join("\n")
        );
    }

    // Highlight the joined output with one dialect; analysis uses each input's
    // own dialect above.
    let dialect = combined_effective_dialect(&documents, explicit_dialect);
    let use_colour = tcl_cli_support::resolve_use_colour(colour.colour, colour.no_colour, &target);
    write_source_output(&target, &rendered, use_colour, dialect, input)?;

    if !target.is_stdout() {
        tcl_cli_support::errln!(
            "optimised {} input(s); rewrites={}",
            documents.len(),
            total_rewrites
        );
    }
    Ok(0)
}

/// `message` as text that stays on one Tcl comment line: a line break is
/// written `\n`, and a final backslash, which would continue the comment, is
/// followed by a full stop.
fn one_comment_line(message: &str) -> String {
    let mut line = message.replace('\r', "\\r").replace('\n', "\\n");
    line.push('\n');
    let last = line.len().saturating_sub(2);
    let continues = tcl_lexer::backslash_continuation_end(line.as_bytes(), last).is_some();
    line.pop();
    if continues {
        line.push('.');
    }
    line
}

/// Which minification tier `tcl minify` runs.
///
/// `--aggressive` wins over `--compact` when both are given, matching the
/// long-standing flag precedence.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MinifyTier {
    /// Whitespace and comments only.
    Default,
    /// `--compact`: also compact proc-local names.
    Compact,
    /// `--aggressive`: optimiser rewrites, compaction, aliasing, and
    /// keyword abbreviations.
    Aggressive,
}

impl MinifyTier {
    /// The tier the `--compact` / `--aggressive` flags select.
    #[must_use]
    pub const fn from_flags(compact: bool, aggressive: bool) -> Self {
        if aggressive {
            Self::Aggressive
        } else if compact {
            Self::Compact
        } else {
            Self::Default
        }
    }
}

/// Per-run minification switches, grouped so the entry point does not take a
/// row of positional booleans.
#[derive(Debug, Clone, Copy)]
pub struct MinifyOptions {
    /// Which tier to run.
    pub tier: MinifyTier,
    /// Emit unique-prefix keyword abbreviations (the inverse of
    /// `--no-abbreviations`). Only consulted for the aggressive tier.
    pub abbreviations: bool,
    /// The script is self-contained (`--isolated`).
    pub isolated: bool,
}

/// `tcl minify` — strip comments, collapse whitespace, join commands.
///
/// Inputs form one bundle before minification. Aggressive optimisation, name
/// compaction and cross-command aliasing therefore operate across the bundle,
/// which must be sourced as one script.
pub fn run_minify(
    input: &InputArgs,
    symbol_map: Option<&Path>,
    options: MinifyOptions,
    colour: &ColourArgs,
) -> anyhow::Result<u8> {
    let MinifyOptions {
        tier,
        abbreviations,
        isolated,
    } = options;
    let documents = input.read_documents()?;
    for document in &documents {
        document.require_faithful_source()?;
    }
    let dialect = combined_effective_dialect(&documents, input.dialect_profile()?);
    let source = combine_sources(&documents);
    let registry = registry_for_dialect(dialect.name);

    let target = OutputTarget::from_arg(input.output.as_deref());
    let use_colour = tcl_cli_support::resolve_use_colour(colour.colour, colour.no_colour, &target);

    let core_tier = match tier {
        MinifyTier::Aggressive => CoreMinifyTier::Aggressive,
        MinifyTier::Compact => CoreMinifyTier::Compact,
        MinifyTier::Default => CoreMinifyTier::Default,
    };
    let result = minify_with_profile(
        &source,
        dialect,
        registry.facts(),
        CoreMinifyOptions {
            tier: core_tier,
            isolated,
            abbreviations,
        },
    );
    for refusal in &result.refusals {
        tcl_cli_support::errln!("minify: {}", refusal.reason());
    }
    let rendered = if target.is_stdout() {
        tcl_ide_format::formatting::close_final_backslash(&result.source).into_owned()
    } else {
        result.source
    };
    let map = result.symbol_map;

    write_highlighted_output(&target, &rendered, use_colour, DEFAULT_TAB_WIDTH, dialect)?;

    if let Some(path) = symbol_map {
        // Plain minification also writes the requested map, even though it
        // performs no renaming and the map is empty.
        let map_text = map.format();
        write_text_output(&OutputTarget::File(path.to_path_buf()), &map_text)?;
    }
    Ok(0)
}

/// `tcl unminify-error` — translate a minified-code error back to original
/// names (and, with both sources, remap line references).
pub fn run_unminify_error(
    symbol_map_path: &Path,
    error: Option<&str>,
    error_file: Option<&Path>,
    minified: Option<&Path>,
    original: Option<&Path>,
    output: Option<&Path>,
) -> anyhow::Result<u8> {
    let symbol_map_text = std::fs::read_to_string(symbol_map_path)
        .with_context(|| format!("failed to read {}", symbol_map_path.display()))?;
    let symbol_map = SymbolMap::parse(&symbol_map_text);

    let error_text = if let Some(text) = error {
        text.to_owned()
    } else if let Some(file) = error_file {
        if file.as_os_str() == "-" {
            std::io::read_to_string(std::io::stdin()).context("failed to read stdin")?
        } else {
            std::fs::read_to_string(file)
                .with_context(|| format!("failed to read {}", file.display()))?
        }
    } else {
        tcl_cli_support::errln!("error: provide --error TEXT or --error-file FILE");
        return Ok(1);
    };

    let mut translated = error_text;
    if let (Some(min_path), Some(orig_path)) = (minified, original) {
        let minified_source = std::fs::read_to_string(min_path)
            .with_context(|| format!("failed to read {}", min_path.display()))?;
        let original_source = std::fs::read_to_string(orig_path)
            .with_context(|| format!("failed to read {}", orig_path.display()))?;
        translated = remap_line_references(&translated, &minified_source, &original_source);
    }
    translated = unminify_error(&translated, &symbol_map);

    let target = OutputTarget::from_arg(output);
    write_text_output(&target, &translated)?;
    Ok(0)
}

#[cfg(test)]
mod tests {
    use super::format_config;

    /// `tcl format` must resolve the document's dialect onto the formatter,
    /// not format everything as modern Tcl. `}{` is the discriminator: TMM
    /// parses it as two words, stock Tcl does not. What the formatter then
    /// writes for each profile is `tcl-lsp-core`'s
    /// `the_irules_profile_alone_decides_the_ghost_separator`.
    #[test]
    fn the_resolved_dialect_reaches_the_formatter() {
        let irules = format_config("f5-irules", None, None, None);
        assert!(irules.profile.is_irules());
        assert!(irules.lexer_config().irules_brace_separator);

        // A Tcl release resolves its own profile.
        let tcl9 = format_config("tcl9.0", None, None, None);
        assert!(!tcl9.profile.is_irules());
        assert!(!tcl9.lexer_config().irules_brace_separator);
    }

    /// The style overrides still apply on top of the profile.
    #[test]
    fn the_style_overrides_apply_on_top_of_the_profile() {
        let cfg = format_config("f5-irules", Some(2), Some("tabs"), Some(70));
        assert!(cfg.profile.is_irules());
        assert_eq!(cfg.indent_size, 2);
        assert_eq!(
            cfg.indent_style,
            tcl_ide_format::formatting::IndentStyle::Tabs
        );
        assert_eq!(cfg.max_line_length, 70);
    }
}
