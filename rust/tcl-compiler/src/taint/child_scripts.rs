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

use std::cell::Cell;
use std::collections::{BTreeMap, BTreeSet, HashMap};

use tcl_core_types::DiagCode;
use tcl_dialect::DialectProfile;
use tcl_lexer::Span;
use tcl_registry::{ArgRole, BodyInterpreter, CommandRegistry, CommandSpec};

use super::shared::{Frame, places_of};
use super::{TaintWarning, find_taint_warnings_for_cu, normalise_var_name, sink_message};
use crate::compilation_unit::{
    CompilationUnit, FunctionUnit, FunctionUnitIdentity, UnitBuildOptions,
};
use crate::ir::Statement;
use crate::ir_helpers::{CommandWord, statement_command_words};
use crate::ssa::{SsaStatement, Symbol, Version};
use crate::unit_scope::CallSiteEvidence;
use crate::value_shapes::parse_command_substitution_with_config;

/// The interpreters inside interpreters in which those that functions share are
/// still followed: each level of them doubles the work.
const MAX_SHARED_DEPTH: usize = 2;

thread_local! {
    /// How many interpreters deep the program being analysed stands.
    static DEPTH: Cell<usize> = const { Cell::new(0) };
}

/// One level of [`DEPTH`].
struct Inside;

impl Inside {
    fn enter() -> Self {
        DEPTH.set(DEPTH.get() + 1);
        Self
    }
}

impl Drop for Inside {
    fn drop(&mut self) {
        DEPTH.set(DEPTH.get() - 1);
    }
}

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
        let scripts: Vec<&Script> = scripts.iter().collect();
        for (at, name) in tainted_scripts(std::slice::from_ref(&scripts), registry, dialect) {
            let script = scripts[at];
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

/// The index of each script that runs input, with the variable that holds it.
/// Each of `functions` gives its scripts in order, and may run before or after
/// the others: a body of the global namespace each, in one program.
fn tainted_scripts(
    functions: &[Vec<&Script>],
    registry: &CommandRegistry,
    dialect: Option<&'static DialectProfile>,
) -> Vec<(usize, String)> {
    let mut source = String::new();
    let mut ends = Vec::new();
    for scripts in functions {
        if functions.len() > 1 {
            source.push_str("namespace eval :: {\n");
        }
        for script in scripts {
            source.push_str(&script.text);
            source.push('\n');
            ends.push(source.len());
        }
        if functions.len() > 1 {
            source.push_str("}\n");
        }
    }
    #[cfg(test)]
    tests::ANALYSES.set(tests::ANALYSES.get() + 1);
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
    let inside = Inside::enter();
    let warnings = find_taint_warnings_for_cu(&cu, registry, dialect);
    drop(inside);
    let runs_it = |warning: &TaintWarning| {
        matches!(warning.code, DiagCode::T100 | DiagCode::T105)
            && !warning.message.contains("numeric coercion")
    };
    let placed = warnings.into_iter().filter(runs_it).filter_map(|warning| {
        let start = warning.span.start() as usize;
        let at = ends.iter().position(|&end| start < end)?;
        Some((at, warning.variable))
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
    let key_of = |symbol: Symbol, version: Version| {
        let version = unit.ssa.binding_version(symbol, version);
        Some(format!("{}#{version}", unit.ssa.var_name(symbol)))
    };
    let found = ScriptCalls::of(unit, registry, dialect, &key_of);
    let mut scripts: BTreeMap<String, Vec<Script>> = BTreeMap::new();
    for (key, subcommand, script) in found.calls {
        if runs_script(&found.interpreters, &key, subcommand.as_deref()) {
            scripts.entry(key).or_default().push(script);
        }
    }
    scripts
}

/// Whether `key` stands for an interpreter and `$i eval` for `interp eval $i`.
fn runs_script(
    interpreters: &HashMap<String, &CommandSpec>,
    key: &str,
    subcommand: Option<&str>,
) -> bool {
    interpreters
        .get(key)
        .is_some_and(|spec| subcommand.is_none_or(|name| interpreter_at(spec, name).is_some()))
}

/// What a function does with interpreters, each under a key for how it names it.
struct ScriptCalls<'a> {
    interpreters: HashMap<String, &'a CommandSpec>,
    /// With the subcommand of a call through the name of an interpreter.
    calls: Vec<(String, Option<String>, Script)>,
}

impl<'a> ScriptCalls<'a> {
    fn of(
        unit: &FunctionUnit,
        registry: &'a CommandRegistry,
        dialect: Option<&'static DialectProfile>,
        key_of: &dyn Fn(Symbol, Version) -> Option<String>,
    ) -> Self {
        let config = tcl_lexer::LexerConfig::for_profile(dialect);
        let mut interpreters: HashMap<String, &CommandSpec> = HashMap::new();
        let mut calls = Vec::new();
        let blocks = unit.ssa.blocks.iter();
        let blocks = blocks.filter(|(id, _)| unit.sccp.executable_blocks.contains(*id));
        for stmt in blocks.flat_map(|(_, block)| &block.statements) {
            if let Statement::AssignValue { value, .. } = &stmt.statement
                && let Some((command, _)) = parse_command_substitution_with_config(value, config)
                && let Some(spec) = makes_interpreters(registry, &command)
            {
                let keys = stmt.defs.iter();
                let keys = keys.filter_map(|(&symbol, &version)| key_of(symbol, version));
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
                let keys = args.iter();
                let keys = keys.filter_map(|word| interpreter(word, stmt, unit, key_of));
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
            let key = path.and_then(|path| interpreter(path, stmt, unit, key_of));
            let text = args.get(body).filter(|word| word.braced_literal);
            if let (Some(key), Some(text)) = (key, text)
                && args.len() == body + 1
            {
                let script = Script {
                    text: text.text.clone(),
                    span: word_span(&stmt.statement, body),
                };
                calls.push((key, subcommand, script));
            }
        }
        Self {
            interpreters,
            calls,
        }
    }
}

/// Where a function runs input that the scripts of another function left in an
/// interpreter which both know by one shared variable, by the function's name.
pub(super) fn find_shared_child_warnings(
    cu: &CompilationUnit,
    registry: &CommandRegistry,
    dialect: Option<&'static DialectProfile>,
) -> HashMap<String, Vec<TaintWarning>> {
    let mut out: HashMap<String, Vec<TaintWarning>> = HashMap::new();
    if DEPTH.get() >= MAX_SHARED_DEPTH {
        return out;
    }
    let mut units = Vec::new();
    let mut interpreters = HashMap::new();
    for (identity, unit) in cu.analysable_body_units_with_identity() {
        let frame = match identity {
            FunctionUnitIdentity::Procedure(_) => Frame::Local,
            FunctionUnitIdentity::Other(name) if !cu.ir_module.body_units.contains_key(name) => {
                Frame::Local
            }
            _ => Frame::Namespace,
        };
        let key_of = |symbol: Symbol, _| {
            let name = unit.ssa.var_name(symbol);
            match &places_of(name, &unit.cfg, &unit.ssa.frame_links, frame)[..] {
                [place] => place.key(),
                _ => None,
            }
        };
        let found = ScriptCalls::of(unit, registry, dialect, &key_of);
        interpreters.extend(found.interpreters);
        units.push((unit, found.calls));
    }
    let mut scripts: BTreeMap<String, Vec<(usize, Script)>> = BTreeMap::new();
    for (at, (_, calls)) in units.iter_mut().enumerate() {
        for (key, subcommand, script) in calls.drain(..) {
            if runs_script(&interpreters, &key, subcommand.as_deref()) {
                scripts.entry(key).or_default().push((at, script));
            }
        }
    }
    for mut scripts in scripts.into_values() {
        scripts.sort_by_key(|(at, script)| (*at, script.span.start()));
        let reads = scripts
            .iter()
            .filter(|(_, script)| may_read_input(&script.text, registry));
        let readers: BTreeSet<usize> = reads.map(|&(at, _)| at).collect();
        let others_read = |user: &usize| readers.iter().any(|reader| reader != user);
        if !scripts.iter().any(|(user, _)| others_read(user)) {
            continue;
        }
        let functions: Vec<Vec<&Script>> = scripts
            .chunk_by(|(one, _), (other, _)| one == other)
            .map(|own| own.iter().map(|(_, script)| script).collect())
            .collect();
        for (at, name) in tainted_scripts(&functions, registry, dialect) {
            let (user, script) = &scripts[at];
            if others_read(user) {
                let of = out.entry(units[*user].0.name.clone()).or_default();
                of.push(warning_at(script.span, name));
            }
        }
    }
    out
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
fn interpreter(
    word: &CommandWord,
    stmt: &SsaStatement,
    unit: &FunctionUnit,
    key_of: &dyn Fn(Symbol, Version) -> Option<String>,
) -> Option<String> {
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
    key_of(symbol, *version)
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

#[cfg(test)]
mod tests {
    use std::fmt::Write as _;

    use super::*;

    thread_local! {
        pub(super) static ANALYSES: Cell<usize> = const { Cell::new(0) };
    }

    /// The analyses of the scripts of a shared interpreter, and the reports.
    fn count(source: &str) -> (usize, usize) {
        let registry = tcl_registry::default_registry();
        let cu = CompilationUnit::build_for(source, registry, false);
        ANALYSES.set(0);
        let found = find_shared_child_warnings(&cu, registry, None);
        (ANALYSES.get(), found.values().map(Vec::len).sum())
    }

    #[test]
    fn issue_3824_a_shared_interpreter_is_analysed_once() {
        for users in [2, 5, 20] {
            let mut all_read = "set i [interp create]\n".to_owned();
            let mut one_reads = all_read.clone();
            let read = "interp eval $i {set y [gets stdin]}";
            writeln!(one_reads, "proc r {{}} {{global i; {read}}}").unwrap();
            for user in 0..users {
                let run = "interp eval $i {eval $y}";
                writeln!(all_read, "proc p{user} {{}} {{global i; {read}; {run}}}").unwrap();
                writeln!(one_reads, "proc p{user} {{}} {{global i; {run}}}").unwrap();
            }
            assert_eq!(count(&all_read), (1, users));
            assert_eq!(count(&one_reads), (1, users));
        }
        let alone =
            "set i [interp create]\nproc p {} {global i; interp eval $i {eval [gets stdin]}}";
        assert_eq!(count(alone).0, 0);
    }

    /// The analyses of all scripts in interpreters, each of which two
    /// procedures share, `levels` deep.
    fn count_nested(levels: usize) -> usize {
        let run = "set y [gets stdin]; eval $y";
        let mut source = run.to_owned();
        for _ in 0..levels {
            source = format!(
                "set i [interp create]\nproc a {{}} {{global i; interp eval $i {{{source}}}}}\nproc b {{}} {{global i; interp eval $i {{{run}}}}}"
            );
        }
        let registry = tcl_registry::default_registry();
        let cu = CompilationUnit::build_for(&source, registry, false);
        ANALYSES.set(0);
        assert!(!find_taint_warnings_for_cu(&cu, registry, None).is_empty());
        assert_eq!(DEPTH.get(), 0);
        ANALYSES.get()
    }

    #[test]
    fn issue_3824_interpreters_in_interpreters_are_followed_to_a_depth() {
        let counts: Vec<usize> = (1..=8).map(count_nested).collect();
        assert_eq!(counts, [3, 9, 17, 25, 33, 41, 49, 57]);
    }
}
