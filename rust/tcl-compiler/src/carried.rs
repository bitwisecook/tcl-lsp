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

//! Positions for scripts that are not written in the document.
//!
//! Lowering follows a script a variable carries (`set c {puts $x}; eval $c`),
//! one a list builds (`eval [list puts $x]`), and the body a passthrough
//! procedure runs in its caller (`proc h {} {uplevel 1 {puts $x}}`). The
//! statements are real, but where they run is not where their text is: the text
//! may be computed, may serve several calls, or may belong to another
//! procedure. Such statements take positions from [`CARRIED_BASE`] up, past the
//! end of any document. No rewrite can then name document text through them,
//! and a statement is still identified by its span. [`written_sites`] gives the
//! statement in the document that runs each one.

use tcl_lexer::Span;

use crate::ir::{Module, Script, for_each_statement};

/// The first position no document reaches.
pub const CARRIED_BASE: u32 = 1 << 31;

/// Whether `position` belongs to a carried script.
#[must_use]
pub const fn is_carried_position(position: u32) -> bool {
    position >= CARRIED_BASE
}

/// Whether `span` belongs to a carried script.
#[must_use]
pub const fn is_carried(span: Span) -> bool {
    is_carried_position(span.start())
}

/// The position after a carried script of `len` bytes placed at `base`.
pub(crate) fn after(base: u32, len: usize) -> u32 {
    base.saturating_add(u32::try_from(len).unwrap_or(u32::MAX))
        .saturating_add(1)
}

/// Whether any statement of `script` is carried.
pub(crate) fn contains_carried(script: &Script) -> bool {
    let mut found = false;
    for_each_statement(script, &mut |stmt| found |= is_carried(stmt.span()));
    found
}

/// The first position no carried script of `module` uses.
pub(crate) fn next_free(module: &Module) -> u32 {
    let mut next = CARRIED_BASE;
    for script in scripts(module) {
        for_each_statement(script, &mut |stmt| {
            if is_carried(stmt.span()) {
                next = next.max(stmt.span().end().saturating_add(1));
            }
        });
    }
    next
}

/// Every carried statement of `module`, with the statement in the document
/// that runs it.
#[must_use]
pub fn written_sites(module: &Module) -> Vec<(Span, Span)> {
    let mut out = Vec::new();
    let mut collect = |script: &Script, mut site: Span| {
        // A carried script follows the statement that runs it.
        for_each_statement(script, &mut |stmt| {
            if is_carried(stmt.span()) {
                out.push((stmt.span(), site));
            } else {
                site = stmt.span();
            }
        });
    };
    collect(&module.top_level, Span::new(0, 0));
    for procedure in module.procedures.values().chain(module.body_units.values()) {
        collect(&procedure.body, procedure.span);
    }
    for method in module.methods.values() {
        collect(&method.body, method.span.unwrap_or(Span::new(0, 0)));
    }
    out
}

/// The place in the document for `span`: itself, or the statement that runs
/// the carried script it lies in.
#[must_use]
pub fn written_span(span: Span, sites: &[(Span, Span)]) -> Span {
    let mut place = span;
    // A procedure a carried script defines has a carried site of its own.
    while is_carried(place) {
        let position = place.start();
        let site = sites
            .iter()
            .filter(|(carried, site)| carried.start() <= position && site.start() < carried.start())
            .max_by_key(|(carried, _)| carried.start())
            .map_or(Span::new(0, 0), |(_, site)| *site);
        place = site;
    }
    place
}

fn scripts(module: &Module) -> impl Iterator<Item = &Script> {
    std::iter::once(&module.top_level)
        .chain(module.procedures.values().map(|procedure| &procedure.body))
        .chain(module.body_units.values().map(|unit| &unit.body))
        .chain(module.methods.values().map(|method| &method.body))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lowering::lower_to_ir;
    use tcl_registry::CommandRegistry;

    fn module(source: &str) -> Module {
        let registry = CommandRegistry::build_default();
        let mut module = lower_to_ir(source, &registry);
        crate::specialise_factories::specialise_factories(&mut module, &registry);
        crate::inline_uplevel::inline_uplevel_passthrough(&mut module, &registry);
        module
    }

    /// Every carried statement has its own span and the call that runs it.
    #[test]
    fn a_carried_script_is_past_the_document_and_names_its_call() {
        for (source, call, count) in [
            (
                "proc p {} {set c {puts $x; puts $y}; eval $c}",
                "eval $c",
                2,
            ),
            ("proc p {} {eval [list puts a]}", "eval [list puts a]", 1),
            ("proc h {} {uplevel 1 {puts $x}}\nproc p {} {h}", "h", 1),
        ] {
            let sites = written_sites(&module(source));
            assert_eq!(sites.len(), count, "{source}: {sites:?}");
            for (carried, site) in &sites {
                assert_eq!(&source[site.as_range()], call, "{source}");
                assert_eq!(written_span(*carried, &sites), *site, "{source}");
            }
        }
    }

    /// A script written as a word of the call is in the document already.
    #[test]
    fn a_script_written_in_the_call_keeps_its_place() {
        let source = "proc h {b} {uplevel 1 $b}\nproc p {} {h {puts $x}}";
        let module = module(source);
        assert_eq!(written_sites(&module), []);
        let crate::ir::Statement::Block { body, .. } = &module.procedures["::p"].body.statements[0]
        else {
            panic!("the call is inlined");
        };
        let span = body.statements[0].span();
        assert_eq!(&source[span.as_range()], "puts $x");
    }

    #[test]
    fn two_carried_scripts_do_not_share_a_span() {
        let sites = written_sites(&module(
            "proc h {} {uplevel 1 {puts $x}}\n\
             proc p {} {set c {puts $x}; eval $c; set c {puts $x}; eval $c; h; h}\n\
             proc q {} {set c {puts $x}; eval $c; h}",
        ));
        let mut spans: Vec<Span> = sites.iter().map(|(carried, _)| *carried).collect();
        assert_eq!(spans.len(), 6);
        spans.sort_by_key(|span| (span.start(), span.end()));
        spans.dedup();
        assert_eq!(spans.len(), 6);
    }

    /// A script written in the call may hold a carried one, which needs
    /// positions apart from those of every other call.
    #[test]
    fn carried_scripts_in_two_calls_do_not_share_a_span() {
        for inner in ["eval [list set u 5]", "uplevel 0 [list set u 5]"] {
            let call = format!("h {{{inner}}}");
            let source = format!(
                "proc h {{b}} {{uplevel 1 $b}}\nproc p {{}} {{{call}; return 1}}\n\
                 proc q {{}} {{{inner}; {call}; return 2}}"
            );
            let sites = written_sites(&module(&source));
            let mut places: Vec<Span> = sites.iter().map(|(carried, _)| *carried).collect();
            places.sort_by_key(|span| (span.start(), span.end()));
            places.dedup();
            assert_eq!(places.len(), 3, "{source}: {sites:?}");
            for (carried, site) in &sites {
                assert_eq!(written_span(*carried, &sites), *site, "{source}: {sites:?}");
            }
        }
    }

    /// A procedure a factory makes comes after the top level's own scripts.
    #[test]
    fn a_factory_does_not_reuse_the_top_levels_positions() {
        let source = "proc make {name v} {\n\
                      proc $name {x} [subst -nocommands {set z 3; puts \\$z; return $v}]\n}\n\
                      eval [list set unused 5]\nmake foo 7";
        let sites = written_sites(&module(source));
        let of_eval: Vec<_> = sites
            .iter()
            .filter(|(_, site)| &source[site.as_range()] == "eval [list set unused 5]")
            .collect();
        assert_eq!(of_eval.len(), 1, "{sites:?}");
        assert!(sites.len() > 1, "{sites:?}");
        for (carried, site) in &sites {
            assert_eq!(written_span(*carried, &sites), *site, "{sites:?}");
        }
        let (carried, _) = of_eval[0];
        assert!(
            sites
                .iter()
                .all(|(other, _)| other == carried || other.start() > carried.end()),
            "{sites:?}"
        );
    }

    #[test]
    fn a_script_in_the_document_is_not_carried() {
        for source in [
            "proc p {} {eval {puts $x}}",
            "proc p {} {uplevel 1 {puts $x}}",
            "proc h {} {uplevel 1 {puts $x}}",
        ] {
            assert!(written_sites(&module(source)).is_empty(), "{source}");
        }
    }
}
