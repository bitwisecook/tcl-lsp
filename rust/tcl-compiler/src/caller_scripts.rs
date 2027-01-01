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

//! The scripts a command runs in its caller's frame, written where they run.
//!
//! `::tcltest::test` is one opaque call to the lowering, though the registry
//! says which of its words are scripts and in what order they run in the frame
//! of the call ([`CommandSpec::test_call`]). [`in_place`] spells
//! the document as if they stood there, with every byte of them at its own
//! position:
//!
//! ```tcl
//! ::tcltest::test t d -body {open_it} -cleanup {close_it} -result {}
//!               if $_ {open_it};   if $_ {close_it}
//! ```
//!
//! The body follows the setup in one branch, since it runs only where that
//! completes, and the cleanup has its own, since it always runs. The condition
//! stands for whatever else decides: the constraints, and a script that ends
//! early. A pass over that text reads the scripts with all it knows of
//! commands, and its positions are the document's.
//!
//! [`CommandSpec::test_call`]: tcl_registry::spec::CommandSpec::test_call

use std::collections::HashSet;

use tcl_core_types::OptCategory;
use tcl_dialect::DialectProfile;
use tcl_lexer::{LexerConfig, Span};
use tcl_registry::invocation_words::{InvocationArguments, InvocationWord};
use tcl_registry::{CommandRegistry, Traits};

use crate::compilation_unit::CompilationUnit;
use crate::compiler_checks::Diagnostic;
use crate::ir::{Script, Statement, for_each_statement};
use crate::optimiser::Optimisation;
use crate::realm::{HeadVerdict, document_realm_bindings_with_config};

/// What a script needs before it to be one that may run, on whatever the
/// scripts before it leave.
const MAY_RUN: &str = "if $_ ";

/// The same, where an unknown command may first have set any variable: a
/// script that ends early leaves other values than its last ones.
const MAY_RUN_AFRESH: &str = "if [_] ";

/// One call that runs scripts in its caller's frame.
struct Host {
    span: Span,
    /// The braced scripts, in the order written, each from its `{` to its `}`,
    /// and whether it goes on from the one before.
    scripts: Vec<(Span, bool)>,
}

/// `source` with each script of `hosts`, after `opening`, standing in the
/// place of the command.
fn in_place(source: &str, hosts: &[Host], opening: &str) -> Option<String> {
    let mut text = source.as_bytes().to_vec();
    for Host { span, scripts } in hosts {
        let mut from = span.start() as usize;
        for &(script, follows) in scripts {
            let open = script.start() as usize;
            if follows {
                // In the place of the closing brace: what is before it may be
                // a comment.
                text[from - 1] = b'\n';
                text[from..=open].fill(b' ');
            } else {
                text[from..open].fill(b' ');
                if from > span.start() as usize {
                    text[from] = b';';
                }
                text[open - opening.len()..open].copy_from_slice(opening.as_bytes());
            }
            from = script.end() as usize;
        }
        let end = (span.end() as usize).max(from);
        text[from..end].fill(b' ');
    }
    String::from_utf8(text).ok()
}

/// Every script of `cu` that may hold a call.
fn all_scripts(cu: &CompilationUnit) -> impl Iterator<Item = &Script> {
    let module = &cu.ir_module;
    std::iter::once(&module.top_level)
        .chain(module.procedures.values().map(|unit| &unit.body))
        .chain(module.body_units.values().map(|unit| &unit.body))
        .chain(module.methods.values().map(|unit| &unit.body))
}

/// The calls in `scripts`, from `cu`, whose scripts [`in_place`] can write
/// out. One inside another's script is left for the pass over the outer one's
/// text.
fn hosts<'a>(
    cu: &CompilationUnit,
    scripts: impl Iterator<Item = &'a Script>,
    registry: &CommandRegistry,
    config: LexerConfig,
) -> Vec<Host> {
    let mut found = Vec::new();
    let mut identities = None;
    let mut visit = |script: &Script| {
        for_each_statement(script, &mut |statement| {
            let runs_scripts = registry
                .get(statement.canonical_command_or_source())
                .is_some_and(|spec| spec.test_call.is_some());
            if !runs_scripts || crate::carried::is_carried(statement.span()) {
                return;
            }
            let identities = identities.get_or_insert_with(|| {
                document_realm_bindings_with_config(&cu.source, config, registry)
            });
            let resolve = |head: &str, at| identities.verdict_at(head, at);
            found.extend(host(&cu.source, statement, registry, &resolve));
        });
    };
    scripts.for_each(&mut visit);
    found.sort_by_key(|host| host.span.start());
    let mut end = 0;
    found.retain(|host| {
        let outermost = host.span.start() >= end;
        end = end.max(host.span.end());
        outermost
    });
    found
}

fn host(
    source: &str,
    statement: &Statement,
    registry: &CommandRegistry,
    resolve: &dyn Fn(&str, u32) -> HeadVerdict,
) -> Option<Host> {
    let (Statement::Call {
        tokens: Some(tokens),
        ..
    }
    | Statement::Barrier {
        tokens: Some(tokens),
        ..
    }) = statement
    else {
        return None;
    };
    let span = statement.span();
    let (_, args) = tokens.word_exprs.split_first()?;
    let HeadVerdict::Builtin(target) = resolve(tokens.argv_texts.first()?, span.start()) else {
        return None;
    };
    let test = registry.get(&target)?.test_call?;
    let values: Vec<InvocationWord<'_>> = args
        .iter()
        .map(crate::registry_invocation::invocation_word)
        .collect();
    let phases = test.scripts(InvocationArguments::structured(&values))?;
    let bytes = source.as_bytes();
    let mut scripts = Vec::new();
    let mut from = span.start();
    let words = [
        (phases.setup, false),
        (phases.body, phases.setup.is_some()),
        (phases.cleanup, false),
    ];
    for (word, follows) in words {
        let Some(word) = word else {
            continue;
        };
        let word = *tokens.argv.get(word + 1)?;
        let (open, close) = (word.start(), word.end());
        let braced =
            bytes.get(open as usize) == Some(&b'{') && bytes.get(close as usize) == Some(&b'}');
        // Nor can one that runs before a script written ahead of it be shown.
        let gap = open.checked_sub(from)? as usize;
        let opening = MAY_RUN_AFRESH.len() + usize::from(!scripts.is_empty());
        if !braced || (!follows && gap < opening) {
            return None;
        }
        scripts.push((Span::new(open, close + 1), follows));
        from = close + 1;
    }
    (!scripts.is_empty()).then_some(Host { span, scripts })
}

/// Whether some command of `source` may give a value from outside.
fn may_read_input(source: &str, registry: &CommandRegistry) -> bool {
    let mentioned = |name: &str| source.contains(name.trim_start_matches(':'));
    [Traits::TAINT_SOURCE, Traits::TAINT_SOURCE_ZERO_ARGS]
        .into_iter()
        .any(|bit| {
            let ensembles = registry.commands_with_subcommand_trait(bit);
            registry.commands_with_trait(bit).into_iter().any(mentioned)
                || ensembles.iter().any(|spec| mentioned(spec.name))
        })
}

/// The text [`in_place`] gives, or `None` without `hosts`.
fn text_in_place(cu: &CompilationUnit, hosts: &[Host], opening: &str) -> Option<String> {
    let has_scripts = !hosts.is_empty();
    has_scripts
        .then(|| in_place(&cu.source, hosts, opening))
        .flatten()
}

/// Append the taint findings in the scripts of `cu` that a command runs in its
/// caller's frame, and those a value they store leads to, less the ones `out`
/// already has.
pub(crate) fn push_taint_checks(
    cu: &CompilationUnit,
    registry: &CommandRegistry,
    dialect: Option<&'static DialectProfile>,
    out: &mut Vec<Diagnostic>,
) {
    if !may_read_input(&cu.source, registry) {
        return;
    }
    let config = LexerConfig::for_profile(dialect);
    let hosts = hosts(cu, all_scripts(cu), registry, config);
    let Some(source) = text_in_place(cu, &hosts, MAY_RUN) else {
        return;
    };
    // `makeFile` in a body is `::tcltest::makeFile` after an import.
    let own: HashSet<String> = cu.ir_module.procedures.keys().cloned().collect();
    let imported = dialect.and_then(|dialect| {
        crate::unit_scope::registry_with_own_imports(&cu.ir_module, registry, dialect, &own)
    });
    let registry = imported.as_deref().unwrap_or(registry);
    let unit = CompilationUnit::build_for_taint(&source, registry, dialect);
    let solved = crate::taint_interproc::solve_interprocedural_taints(&unit, registry, dialect);
    let mut found = Vec::new();
    crate::compiler_checks::push_taint_checks(&unit, registry, dialect, &solved, &mut found);
    for finding in found {
        let known = |other: &Diagnostic| other.span == finding.span && other.code == finding.code;
        if finding.code.as_str().starts_with('T') && !out.iter().any(known) {
            out.push(finding);
        }
    }
}

/// The rewrites inside the scripts that a command of the top level runs in its
/// frame. Only those that compute the same value in the same place: the
/// result of a script counts, and so does each store before an error, which
/// the command catches. A call in a procedure has none, since the optimiser
/// follows the variables there into the rest of the body.
pub(crate) fn optimisations(
    cu: &CompilationUnit,
    registry: &CommandRegistry,
    dialect: Option<&'static DialectProfile>,
) -> Vec<Optimisation> {
    let config = LexerConfig::for_profile(dialect);
    let top_level = std::iter::once(&cu.ir_module.top_level);
    let hosts = hosts(cu, top_level, registry, config);
    let Some(source) = text_in_place(cu, &hosts, MAY_RUN_AFRESH) else {
        return Vec::new();
    };
    let unit = dialect.map_or_else(
        || CompilationUnit::build_for_with_config(&source, registry, false, config),
        |profile| CompilationUnit::build_for_profile(&source, registry, false, profile),
    );
    let mut unit = unit.with_interprocedural(registry, dialect);
    unit.other_irules.clone_from(&cu.other_irules);
    let mut found = crate::optimiser::optimise_unit(&unit, registry, dialect);
    let inside = |opt: &Optimisation| {
        let in_place = matches!(
            opt.code.opt_category(),
            Some(OptCategory::ConstantFolding | OptCategory::Readability)
        );
        in_place
            && !opt.replacement.is_empty()
            && hosts
                .iter()
                .flat_map(|host| &host.scripts)
                .any(|(script, _)| {
                    script.start() < opt.span.start() && opt.span.end() < script.end()
                })
    };
    let split: HashSet<u32> = found
        .iter()
        .filter(|opt| !inside(opt))
        .filter_map(|opt| opt.group)
        .collect();
    found.retain(|opt| inside(opt) && opt.group.is_none_or(|group| !split.contains(&group)));
    found
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::optimiser::{apply_optimisations, optimise_with_dialect};

    const HEAD: &str = "package require tcltest\n";

    fn optimised(test: &str) -> String {
        let source = format!("{HEAD}{test}");
        let found = optimise_with_dialect(
            &source,
            &CommandRegistry::build_default(),
            Some(DialectProfile::plain_tcl()),
        );
        apply_optimisations(&source, &found)[HEAD.len()..].to_owned()
    }

    fn tainted(test: &str) -> Vec<String> {
        let source = format!("{HEAD}{test}");
        let registry = CommandRegistry::build_default();
        let dialect = Some(DialectProfile::plain_tcl());
        let unit = CompilationUnit::build_for_profile(
            &source,
            &registry,
            false,
            DialectProfile::plain_tcl(),
        )
        .with_interprocedural(&registry, dialect);
        crate::compiler_checks::run_all_checks(&unit, &registry, dialect)
            .into_iter()
            .filter(|found| found.code.as_str() == "T100")
            .map(|found| {
                source[found.span.start() as usize..]
                    .chars()
                    .take(9)
                    .collect()
            })
            .collect()
    }

    #[test]
    fn taint_is_followed_through_each_script() {
        for (test, count) in [
            (
                "::tcltest::test t d -body {\n set x [gets stdin]\n eval $x\n}",
                1,
            ),
            (
                "::tcltest::test t d -setup {set x [gets stdin]} -body {eval $x}",
                1,
            ),
            (
                "::tcltest::test t d -body {set x [gets stdin]} -cleanup {eval $x}",
                1,
            ),
            ("::tcltest::test t d {set x [gets stdin]; eval $x} {}", 1),
            (
                "::tcltest::test o d -body {::tcltest::test i d -body {set x [gets stdin]; eval $x}}",
                1,
            ),
            ("set x [gets stdin]\n::tcltest::test t d -body {eval $x}", 1),
            (
                "::tcltest::test t d -setup {set x [gets stdin]} -body {set x 1; eval $x}",
                0,
            ),
            ("::tcltest::test t d -body {set x 1; eval $x}", 0),
            (
                "::tcltest::test t d -match {set x [gets stdin]; eval $x}",
                0,
            ),
            // Another command of that name.
            (
                "proc ::tcltest::test args {}\n::tcltest::test t d {set x [gets stdin]; eval $x} {}",
                0,
            ),
        ] {
            assert_eq!(tainted(test).len(), count, "{test}: {:?}", tainted(test));
        }
    }

    #[test]
    fn a_script_is_rewritten_where_it_stands() {
        for (test, expected) in [
            (
                "::tcltest::test t d -body {\n set x [expr {1 + 2}]\n return $x\n} -result 3",
                "::tcltest::test t d -body {\n set x [expr {1 + 2}]\n return 3\n} -result 3",
            ),
            (
                "::tcltest::test t d -setup {set x 3} -body {return $x} -result 3",
                "::tcltest::test t d -setup {set x 3} -body {return 3} -result 3",
            ),
        ] {
            assert_eq!(optimised(test), expected);
        }
    }

    #[test]
    fn a_script_that_may_end_early_keeps_its_stores() {
        for test in [
            "::tcltest::test t d {set x 3; error e; set x 4} 1",
            "set x 4\n::tcltest::test t d {return $x} 4",
            "set x 4\n::tcltest::test a d {set x 3; error e; set x 4} 1\n::tcltest::test b d {return $x} 3",
            "::tcltest::test t d -body {set x 3; error e; set x 4} -cleanup {return $x}",
            "::tcltest::test t d {set a 1; set b 2} 2",
            "proc p {} {::tcltest::test t d {set x 3; error e; set x 4} 1; return $x}",
        ] {
            assert_eq!(optimised(test), test);
        }
    }
}
