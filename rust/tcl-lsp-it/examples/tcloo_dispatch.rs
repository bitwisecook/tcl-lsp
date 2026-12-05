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

// Coverage-stat arithmetic: counts cast to f64 for percentages and to u32 for
// LSP positions; the magnitudes are tiny, so truncation/precision loss is moot.
#![allow(clippy::cast_precision_loss, clippy::cast_possible_truncation)]
// A diagnostic example reads top to bottom as one scenario.
#![allow(clippy::too_many_lines)]

use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;

use tcl_binding::declarations::ClassDef;
use tcl_compiler::compilation_unit::{CompilationUnit, UnitBuildOptions};
use tcl_diagnostics::analyser::{Analyser, build_class_hierarchy};
use tcl_ide_names::method_symbol;
use tcl_ide_tokens::legend_token_types;
use tcl_ide_tokens::semantic_tokens::{TokenAnalysis, TokenHighlighter, WorkspaceTokenFacts};
use tcl_lexer::{LexerConfig, LineIndex, TokenType};
use tcl_model::input::ResolvedAnalysisInput;
use tcl_source::segment::SegmentedCommand;
use tcl_source::segment::segment_commands_with_offset_and_config;

#[derive(Default, Clone, Copy)]
struct Counts {
    resolved: usize,
    total: usize,
}
impl Counts {
    fn add(&mut self, resolved: bool) {
        self.total += 1;
        self.resolved += usize::from(resolved);
    }
    fn rate(self) -> f64 {
        if self.total == 0 {
            0.0
        } else {
            self.resolved as f64 / self.total as f64
        }
    }
}

fn main() {
    tcl_catalogue::install().expect("the shipped surface set installs");
    let dirs: Vec<String> = std::env::args().skip(1).collect();
    if dirs.is_empty() {
        eprintln!("usage: tcloo_dispatch <dir|file>...");
        std::process::exit(2);
    }
    let dialect = "tcl9.0";
    let environment = tcl_registry::model::ingress::resolve_environment(dialect);
    let context = environment.default_context_registry();
    let registry = context.commands().as_ref();
    let config = LexerConfig::for_file_grammar(environment.grammar());
    let input = ResolvedAnalysisInput::new(
        environment.analyser_profile(),
        environment.unit_profile(),
        Arc::clone(&context),
        config,
    );
    let method_token_idx = legend_token_types()
        .iter()
        .position(|token| *token == "method")
        .expect("method token type in legend") as u32;

    // Per receiver-form and overall tallies.
    let mut by_form: HashMap<&'static str, Counts> = HashMap::new();
    let mut total = Counts::default();
    let mut query_without_candidate = 0usize;
    let mut files = 0usize;

    let mut args = dirs;
    // `--project` builds a workspace-merged class hierarchy across all files
    // (the shipping server's cross-file mode); default is single-file local.
    let project_mode = args.first().map(String::as_str) == Some("--project");
    if project_mode {
        args.remove(0);
    }
    let mut paths = Vec::new();
    for d in &args {
        collect_tcl(Path::new(d), &mut paths);
    }

    // Project mode: first pass unions every file's classes into one hierarchy.
    let project_hierarchy = project_mode.then(|| {
        let mut merged: HashMap<String, ClassDef> = HashMap::new();
        for path in &paths {
            if let Ok(src) = std::fs::read_to_string(path) {
                let analysis = Analyser::new()
                    .with_resolved_input(input.clone())
                    .analyse(&src, environment.id());
                for (name, class) in analysis.all_classes {
                    merged.entry(name).or_insert(class);
                }
            }
        }
        build_class_hierarchy(merged)
    });

    for path in &paths {
        let Ok(src) = std::fs::read_to_string(path) else {
            continue;
        };
        // Only files that mention an object system are interesting.
        if !src.contains("oo::") && !src.contains("snit::") && !src.contains("itcl::") {
            continue;
        }
        files += 1;
        let cu = CompilationUnit::build_with_analysis_input(
            &src,
            UnitBuildOptions {
                registry: registry.facts(),
                defer_top_level: false,
                config,
                dialect: Some(input.unit_profile()),
                external_call_sites: None,
                declared_commands: None,
            },
            None,
            &input,
        );
        let analysis = Analyser::new()
            .with_resolved_input(input.clone())
            .analyse(&src, environment.id());
        let source_query_spans: std::collections::HashSet<u32> =
            method_symbol::source_queries(&analysis)
                .into_iter()
                .filter(|query| !query.is_declaration())
                .map(|query| query.span().start())
                .collect();
        let project_token_kinds = project_hierarchy.as_ref().map(|hierarchy| {
            let semantic_tokens = TokenHighlighter::default().full(
                &src,
                Some(&cu),
                TokenAnalysis::Workspace {
                    facts: WorkspaceTokenFacts {
                        classes: Some(hierarchy),
                        analysis: Some(&analysis),
                        ..WorkspaceTokenFacts::default()
                    },
                    standalone: None,
                },
            );
            decode_kinds(&semantic_tokens.data)
        });
        let line_index = LineIndex::new(&src);

        let mut sites = Vec::new();
        collect_sites(&src, 0, config, &mut sites, 0);
        for (form, method_start) in sites {
            let resolved = if project_mode {
                let kinds = project_token_kinds
                    .as_ref()
                    .expect("project mode has a merged class hierarchy");
                let position = line_index.position_at_utf16(method_start, &src);
                kinds.get(&(position.line, position.character.get())) == Some(&method_token_idx)
            } else {
                let position = line_index.position_at_utf16(method_start, &src);
                let selected = src.get(..method_start as usize).is_some()
                    && line_index.offset_at_utf16(position.line, position.character, &src)
                        == method_start
                    && matches!(
                        method_symbol::local_candidate(
                            &src,
                            &analysis,
                            position.line,
                            position.character.get()
                        ),
                        std::ops::ControlFlow::Break(Some(_)),
                    );
                if source_query_spans.contains(&method_start) && !selected {
                    query_without_candidate += 1;
                }
                selected
            };
            by_form.entry(form).or_default().add(resolved);
            total.add(resolved);
        }
    }

    println!("# TclOO dispatch selection and presentation report");
    if project_mode {
        println!(
            "project mode reports semantic-token presentation for cross-file candidates; this is not a typed source-target verdict"
        );
        println!("files with OO: {files}   dispatch sites: {}", total.total);
        println!();
        println!("| receiver form | method token | sites | rate |");
    } else {
        println!("single-file mode counts actual typed source-method queries");
        println!("files with OO: {files}   dispatch sites: {}", total.total);
        println!();
        println!("| receiver form | selected target | sites | rate |");
    }
    println!("|---|--:|--:|--:|");
    let mut forms: Vec<_> = by_form.iter().collect();
    forms.sort_by_key(|(_, c)| std::cmp::Reverse(c.total));
    for (form, c) in forms {
        println!(
            "| {form} | {} | {} | {:.1}% |",
            c.resolved,
            c.total,
            c.rate() * 100.0
        );
    }
    println!(
        "| **all** | **{}** | **{}** | **{:.1}%** |",
        total.resolved,
        total.total,
        total.rate() * 100.0
    );
    if !project_mode {
        println!(
            "non-declaration source queries without a selected candidate at a dispatch site: {query_without_candidate}"
        );
    }
}

/// Recursively segment `text` and record each object-dispatch site as
/// `(receiver-form, method-word byte start)`.  Descends into braced scripts and
/// `[…]` substitutions so method bodies / procs / loop bodies are covered.
fn collect_sites(
    source: &str,
    base: u32,
    config: LexerConfig,
    out: &mut Vec<(&'static str, u32)>,
    depth: u32,
) {
    if depth > 40 {
        return;
    }
    // Segment with local spans (offset 0); `base` is the absolute byte offset of
    // `source`, added only when recording an absolute position.
    for seg in segment_commands_with_offset_and_config(source, 0, config) {
        if let (Some(head), Some(method_tok)) = (seg.argv.first(), seg.argv.get(1))
            && let Some(form) = receiver_form(head, &seg)
        {
            out.push((form, base + method_tok.span.start()));
        }
        // Recurse into braced-script words and `[…]` substitutions.
        for (i, tok) in seg.argv.iter().enumerate() {
            if !seg.single_token_word.get(i).copied().unwrap_or(false) {
                continue;
            }
            let (co, close) = match tok.kind {
                TokenType::Str => (tok.content_offset as usize, 1usize),
                TokenType::Cmd => (tok.content_offset as usize, 0usize),
                _ => continue,
            };
            let s = tok.span.start() as usize + co;
            let e = (tok.span.end() as usize)
                .saturating_sub(close)
                .min(source.len());
            if e > s
                && let Some(inner) = source.get(s..e)
            {
                collect_sites(
                    inner,
                    base + u32::try_from(s).unwrap_or(0),
                    config,
                    out,
                    depth + 1,
                );
            }
        }
    }
}

/// The object-receiver form of a command head, or `None` when the head is not
/// an object dispatch (an ordinary command / bareword).
fn receiver_form(head: &tcl_lexer::Token, seg: &SegmentedCommand) -> Option<&'static str> {
    match head.kind {
        TokenType::Var => Some("$var"),
        TokenType::Cmd => Some("[cmd]"),
        TokenType::Esc if seg.texts.first().map(String::as_str) == Some("my") => Some("my"),
        _ => None,
    }
}

fn decode_kinds(data: &[u32]) -> HashMap<(u32, u32), u32> {
    let mut out = HashMap::new();
    let (mut line, mut col) = (0u32, 0u32);
    for c in data.chunks(5) {
        let [dl, dc, _len, kind, _mods] = *c else {
            break;
        };
        if dl > 0 {
            line += dl;
            col = dc;
        } else {
            col += dc;
        }
        out.insert((line, col), kind);
    }
    out
}

fn collect_tcl(p: &Path, out: &mut Vec<std::path::PathBuf>) {
    if p.is_dir() {
        if let Ok(rd) = std::fs::read_dir(p) {
            for e in rd.flatten() {
                collect_tcl(&e.path(), out);
            }
        }
    } else if p.extension().is_some_and(|x| x == "tcl") {
        out.push(p.to_path_buf());
    }
}
