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

mod byte_array;
mod commit;
mod expr;
mod hints;
mod phi;
mod sharing;
mod source_context;
mod thunking;
mod use_site;

#[allow(unused_imports)]
pub(crate) use tcl_compiler::shimmer::*;

/// First-use commitments per SSA symbol of one function: the versions'
/// public commitments, kept only where every version agrees.
pub(crate) fn first_use_commitments_for_function(
    function: &tcl_compiler::compilation_unit::FunctionUnit,
    registry: &tcl_registry::CommandRegistry,
) -> std::collections::HashMap<tcl_compiler::ssa::Symbol, tcl_registry::TclType> {
    let mut symbols = std::collections::HashMap::new();
    for ((symbol, _version), value) in first_use_value_commitments_for_function(function, registry)
    {
        symbols
            .entry(symbol)
            .and_modify(|previous: &mut Option<tcl_registry::TclType>| {
                if *previous != Some(value) {
                    *previous = None;
                }
            })
            .or_insert(Some(value));
    }
    symbols
        .into_iter()
        .filter_map(|(symbol, value)| value.map(|value| (symbol, value)))
        .collect()
}

/// [`first_use_commitments_for_function`] for every analysable function,
/// keyed by function name and then variable name.
pub(crate) fn first_use_commitments_for_cu(
    cu: &tcl_compiler::compilation_unit::CompilationUnit,
    registry: &tcl_registry::CommandRegistry,
) -> std::collections::HashMap<String, std::collections::HashMap<String, tcl_registry::TclType>> {
    let mut out = std::collections::HashMap::new();
    for fu in cu.analysable_functions() {
        let agreed: std::collections::HashMap<String, tcl_registry::TclType> =
            first_use_commitments_for_function(fu, registry)
                .into_iter()
                .map(|(symbol, value)| (fu.ssa.var_name(symbol).to_owned(), value))
                .collect();
        if !agreed.is_empty() {
            out.insert(fu.name.clone(), agreed);
        }
    }
    out
}

/// A Tcl 9.0 unit built with the real interpreter's captured native entry,
/// kept with that interpreter for the representation-projection controls.
pub(crate) fn retained_representation_unit(
    source: &str,
    context: std::sync::Arc<tcl_registry::model::ContextRegistry>,
) -> crate::unit_support::native_entry::RetainedNativeUnit {
    let profile = tcl_dialect::DialectProfile::find("tcl9.0").unwrap();
    let (owner, captured) =
        crate::unit_support::native_entry::captured_native_entry_with_owner(profile);
    let entry = tcl_compiler::command_binding::SourceAnalysisEntry {
        native_entry: Some(std::sync::Arc::new(captured)),
        invocation_dialect: Some(tcl_native_model::InvocationDialect::of_profile(profile)),
        native_compilation: tcl_compiler::environment_ingress::authoring_native_compilation(),
        ..Default::default()
    };
    let unit = tcl_compiler::compilation_unit::CompilationUnit::build_with_context_registry(
        source,
        tcl_compiler::compilation_unit::UnitBuildOptions {
            registry: context.commands(),
            defer_top_level: false,
            config: tcl_lexer::LexerConfig::for_dialect("tcl9.0"),
            dialect: Some(profile),
            external_call_sites: None,
            declared_commands: None,
        },
        Some(&entry),
        std::sync::Arc::clone(&context),
    );
    crate::unit_support::native_entry::RetainedNativeFixture::new(unit, owner)
}

mod tests {
    #[allow(unused_imports)]
    use self::src_scope::*;
    #[allow(unused_imports)]
    mod src_scope {
        pub use std::collections::{HashMap, HashSet};
        pub use tcl_compiler::cfg::{BlockId, Function as CfgFunction};
        pub use tcl_compiler::shimmer::*;
        pub use tcl_compiler::signature_scan::variable_symbol::SignatureSourceVariableSlot;
        pub use tcl_compiler::ssa::{SsaFunction, ValueKey};
        pub use tcl_compiler::types::TypeLattice;
        pub use tcl_core_types::DiagCode;
        pub use tcl_lexer::Span;
        pub use tcl_registry::{BytePayloadSpec, CommandRegistry, TclType};
    }
    use tcl_registry::CommandRegistry;

    fn registry() -> CommandRegistry {
        CommandRegistry::build_default()
    }

    #[test]
    fn first_use_symbols_keep_the_actual_function_and_refuse_missing_input() {
        crate::install_surfaces();
        let context =
            tcl_registry::model::ingress::resolve_environment("tcl9.0").default_context_registry();
        let registry = context.commands();
        let unit = crate::unit_p09::shimmer::retained_representation_unit(
            "set value {1 2 3}; llength $value",
            std::sync::Arc::clone(&context),
        );
        let original =
            crate::unit_p09::shimmer::first_use_commitments_for_function(&unit.top_level, registry);
        assert!(original.values().any(|value| *value == TclType::List));
        let mut renamed = unit.top_level.clone();
        renamed.name = "unrelated reporting label".to_owned();
        assert_eq!(
            crate::unit_p09::shimmer::first_use_commitments_for_function(&renamed, registry),
            original
        );
        renamed.source_metadata_input = None;
        assert!(
            crate::unit_p09::shimmer::first_use_commitments_for_function(&renamed, registry)
                .is_empty()
        );
        let mut foreign = CommandRegistry::build_default();
        let mut changed = foreign.get("set").unwrap().clone();
        changed.name = "unrelated";
        foreign.insert(changed);
        assert!(
            crate::unit_p09::shimmer::first_use_commitments_for_function(&unit.top_level, &foreign)
                .is_empty()
        );
    }

    /// API smoke-test: both entry points accept an empty unit.
    #[test]
    fn find_shimmer_warnings_empty_function() {
        crate::install_surfaces();
        let cu = tcl_compiler::compilation_unit::CompilationUnit::build_for("", &registry(), false);
        assert_eq!(
            find_shimmer_warnings_for_cu(&cu, &registry()),
            [] as [tcl_compiler::shimmer::ShimmerWarning; 0]
        );
        assert_eq!(find_thunking_warnings_for_cu(&cu, &registry()).len(), 0);
    }
}
