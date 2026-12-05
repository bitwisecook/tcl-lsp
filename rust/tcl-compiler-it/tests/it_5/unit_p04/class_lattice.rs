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

//! Moved from `tcl-compiler/src/analyser/class_lattice.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use tcl_compiler::compilation_unit::CompilationUnit;
use tcl_diagnostics::analyser::class_lattice::{
    AblationConfig, DispatchVerdict, NsContext, SiteReport, analyse_dispatch,
};
use tcl_diagnostics::analyser::state::Analyser;

/// The dispatch verdicts for `src`'s `$obj method` sites against the file's
/// own class index, as `tcl-compiler-it`'s `mro_lattice_adversarial` does.
fn resolve(src: &str) -> Vec<SiteReport> {
    let reg = tcl_registry::model::ingress::static_context_for("tcl8.6").commands();
    let mut a = Analyser::new();
    let result = a.analyse(src, "tcl8.6");
    let cu = CompilationUnit::build_for_dialect(src, reg.facts(), false, "tcl8.6")
        .with_interprocedural(
            reg.facts(),
            Some(tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile()),
        );
    let ns = NsContext::from_result(&result);
    analyse_dispatch(
        &cu,
        &result.all_classes,
        &a.var_command_sites,
        &ns,
        &AblationConfig::full(),
        tcl_lexer::LexerConfig::default(),
    )
    .0
}

/// `set x [Foo new]` with `Foo` defined in the file binds `x` to `::Foo`.
/// (Rewritten from the private `classify_rhs`: the observation is the
/// verdict `analyse_dispatch` gives the `$x go` site.)
#[test]
fn classify_constructor_in_index() {
    crate::install_surfaces();
    let reports = resolve("oo::class create Foo {method go {} {}}\nset x [Foo new]\n$x go");
    let [report] = reports.as_slice() else {
        panic!("one site: {reports:?}")
    };
    match &report.verdict {
        DispatchVerdict::Resolved {
            classes,
            method_known,
            ..
        } => {
            assert_eq!(classes.iter().collect::<Vec<_>>(), ["::Foo"]);
            assert!(method_known);
        }
        v @ DispatchVerdict::Abstain(_) => panic!("{v:?}"),
    }
}

/// A call to a method the concrete class lacks is resolved, with the method
/// unknown. (Rewritten from the private `resolve`.)
#[test]
fn resolve_concrete_missing_method_is_resolved_but_unknown() {
    crate::install_surfaces();
    let reports = resolve("oo::class create A {method bark {} {}}\nset x [A new]\n$x fly");
    match &reports[0].verdict {
        DispatchVerdict::Resolved { method_known, .. } => assert!(!method_known),
        v @ DispatchVerdict::Abstain(_) => panic!("{v:?}"),
    }
}
