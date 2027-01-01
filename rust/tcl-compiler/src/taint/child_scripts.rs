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
//! Scripts that run one after another in the same interpreter: `$i eval {set y
//! [gets stdin]}` leaves input there for `interp eval $i {eval $y}`. They are
//! analysed together, as the one program they are.

use std::collections::{BTreeMap, HashMap};

use tcl_core_types::DiagCode;
use tcl_dialect::DialectProfile;
use tcl_lexer::Span;
use tcl_registry::{ArgRole, BodyInterpreter, CommandRegistry, CommandSpec};

use super::{TaintWarning, find_taint_warnings_for_cu, normalise_var_name, sink_message};
use crate::compilation_unit::{CompilationUnit, FunctionUnit, UnitBuildOptions};
use crate::ir::Statement;
use crate::ir_helpers::{CommandWord, statement_command_words};
use crate::ssa::SsaStatement;
use crate::unit_scope::CallSiteEvidence;
use crate::value_shapes::parse_command_substitution_with_config;

/// A script in braces that a call runs in another interpreter.
struct Script {
    text: String,
    /// The word in the source.
    span: Span,
}

/// Where the scripts that `unit` gives one interpreter run input that they
/// read, and `known` does not warn about the call already.
pub(super) fn find_child_script_warnings(
    unit: &FunctionUnit,
    registry: &CommandRegistry,
    dialect: Option<&'static DialectProfile>,
    known: &[TaintWarning],
) -> Vec<TaintWarning> {
    let mut out: Vec<TaintWarning> = Vec::new();
    for mut scripts in scripts_by_interpreter(unit, registry, dialect).into_values() {
        if !scripts
            .iter()
            .any(|script| may_read_input(&script.text, registry))
        {
            continue;
        }
        scripts.sort_by_key(|script| script.span.start());
        for (script, name) in tainted_scripts(&scripts, registry, dialect) {
            let warns = |warning: &TaintWarning| {
                warning.code == DiagCode::T105
                    && warning.span.start() <= script.span.start()
                    && script.span.start() < warning.span.end()
            };
            if !known.iter().chain(&out).any(warns) {
                out.push(warning_at(script.span, name));
            }
        }
    }
    out
}

/// Whether `script` names a source of input with its arguments, also in the body
/// of a procedure that it defines.
pub(super) fn may_read_input(script: &str, registry: &CommandRegistry) -> bool {
    let words: Vec<&str> = script
        .split(|c: char| c.is_whitespace() || "{}[]\";".contains(c))
        .filter(|word| !word.is_empty())
        .collect();
    let surface = registry.own_surface_query();
    (0..words.len()).any(|at| {
        let args = &words[at + 1..words.len().min(at + 4)];
        tcl_registry::taint::is_taint_source(registry, words[at], args, surface)
    })
}

fn warning_at(span: Span, name: String) -> TaintWarning {
    let sink = "interpreter".to_owned();
    TaintWarning {
        span,
        message: sink_message(DiagCode::T105, &name, &sink),
        variable: name,
        sink_command: sink,
        code: DiagCode::T105,
        replacement: None,
        fixes: Vec::new(),
    }
}

/// The scripts that run input, with the variable that holds it.
fn tainted_scripts<'a>(
    scripts: &'a [Script],
    registry: &CommandRegistry,
    dialect: Option<&'static DialectProfile>,
) -> Vec<(&'a Script, String)> {
    let mut source = String::new();
    let mut ends = Vec::with_capacity(scripts.len());
    for script in scripts {
        source.push_str(&script.text);
        source.push('\n');
        ends.push(source.len());
    }
    let cu = CompilationUnit::build_with_options(
        &source,
        UnitBuildOptions {
            registry,
            defer_top_level: false,
            config: tcl_lexer::LexerConfig::for_profile(dialect),
            dialect,
            external_call_sites: Some(&CallSiteEvidence::default()),
            source_binding_files: None,
            declared_commands: None,
            other_irules: None,
        },
    )
    .with_interprocedural(registry, dialect);
    let warnings = find_taint_warnings_for_cu(&cu, registry, dialect);
    let runs_it = |warning: &TaintWarning| {
        matches!(warning.code, DiagCode::T100 | DiagCode::T105)
            && !warning.message.contains("numeric coercion")
    };
    let placed = warnings.into_iter().filter(runs_it).filter_map(|warning| {
        let start = warning.span.start() as usize;
        let at = ends.iter().position(|&end| start < end)?;
        Some((&scripts[at], warning.variable))
    });
    placed.collect()
}

/// The scripts a function gives each interpreter that it names in one way
/// throughout: by a word, or by one value of a variable.
fn scripts_by_interpreter(
    unit: &FunctionUnit,
    registry: &CommandRegistry,
    dialect: Option<&'static DialectProfile>,
) -> BTreeMap<String, Vec<Script>> {
    let config = tcl_lexer::LexerConfig::for_profile(dialect);
    let mut interpreters: HashMap<String, &CommandSpec> = HashMap::new();
    let mut found: Vec<(String, Option<String>, Script)> = Vec::new();
    for (id, block) in &unit.ssa.blocks {
        if !unit.sccp.executable_blocks.contains(id) {
            continue;
        }
        for stmt in &block.statements {
            if let Statement::AssignValue { value, .. } = &stmt.statement
                && let Some((command, _)) = parse_command_substitution_with_config(value, config)
                && let Some(spec) = makes_interpreters(registry, &command)
            {
                let places = stmt.defs.iter();
                let keys = places
                    .map(|(&symbol, version)| format!("{}#{version}", unit.ssa.var_name(symbol)));
                interpreters.extend(keys.map(|key| (key, spec)));
            }
            let Some(words) = statement_command_words(&stmt.statement) else {
                continue;
            };
            let Some((head, args)) = words.split_first() else {
                continue;
            };
            let texts: Vec<&str> = args.iter().map(|word| word.text.as_str()).collect();
            let (path, body, subcommand) = if let Some(spec) =
                makes_interpreters(registry, &head.text)
            {
                let keys = args.iter().filter_map(|word| interpreter(word, stmt, unit));
                interpreters.extend(keys.map(|key| (key, spec)));
                let Some(path) = texts.first().and_then(|name| interpreter_at(spec, name)) else {
                    continue;
                };
                let bodies = registry.arg_indices_for_role(&head.text, &texts, ArgRole::Body);
                let &[body] = &bodies[..] else { continue };
                (args.get(path), body, None)
            } else if registry.get(&head.text).is_none() && args.len() == 2 {
                (Some(head), 1, Some(texts[0].to_owned()))
            } else {
                continue;
            };
            let key = path.and_then(|path| interpreter(path, stmt, unit));
            let text = args.get(body).filter(|word| word.braced_literal);
            if let (Some(key), Some(text)) = (key, text)
                && args.len() == body + 1
            {
                let script = Script {
                    text: text.text.clone(),
                    span: word_span(&stmt.statement, body),
                };
                found.push((key, subcommand, script));
            }
        }
    }
    let mut scripts: BTreeMap<String, Vec<Script>> = BTreeMap::new();
    for (key, subcommand, script) in found {
        // `$i eval` is `interp eval $i`.
        let runs = interpreters.get(&key).is_some_and(|spec| {
            subcommand.is_none_or(|name| interpreter_at(spec, &name).is_some())
        });
        if runs {
            scripts.entry(key).or_default().push(script);
        }
    }
    scripts
}

/// The command, if it runs scripts in interpreters that it is given by name.
fn makes_interpreters<'a>(registry: &'a CommandRegistry, command: &str) -> Option<&'a CommandSpec> {
    registry.get(command).filter(|spec| {
        let mut subs = spec.subcommands.iter();
        subs.any(|sub| interpreter_at(spec, sub.name).is_some())
    })
}

/// The argument of the subcommand that names the interpreter its script runs in.
fn interpreter_at(spec: &CommandSpec, subcommand: &str) -> Option<usize> {
    match spec.resolve_subcommand(subcommand)?.body_interpreter {
        BodyInterpreter::Argument(path) => Some(usize::from(path)),
        BodyInterpreter::Current => None,
    }
}

/// What tells the interpreter in `word` from others in the function.
fn interpreter(word: &CommandWord, stmt: &SsaStatement, unit: &FunctionUnit) -> Option<String> {
    if !word.substituted {
        return Some(word.text.clone());
    }
    let symbol = unit.ssa.var_symbol(normalise_var_name(&word.text))?;
    let name = unit.ssa.var_name(symbol);
    let is_whole = word
        .text
        .strip_prefix("${")
        .and_then(|text| text.strip_suffix('}'))
        == Some(name);
    let version = stmt.uses.get(&symbol).filter(|_| is_whole)?;
    let version = unit.ssa.binding_version(symbol, *version);
    Some(format!("{name}#{version}"))
}

/// The span of argument `index`, or of the statement.
fn word_span(stmt: &Statement, index: usize) -> Span {
    let (Statement::Call { tokens, .. } | Statement::Barrier { tokens, .. }) = stmt else {
        return stmt.span();
    };
    let words = tokens.as_ref().map(|tokens| &tokens.argv);
    words
        .and_then(|words| words.get(index + 1))
        .copied()
        .unwrap_or_else(|| stmt.span())
}
