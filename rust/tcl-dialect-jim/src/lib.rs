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

//! Jim Tcl's native command rows.
//!
//! The Jim roster loaded from `SpecTcl` remains owned by `tcl-spectcl`; this
//! crate contains only the Rust-authored rows and source-class recipe.

mod alias_;
mod catch_;
mod concat_;
mod error_;
mod exists_;
mod expr_;
mod info_jim;
mod interp;
mod jim_arithmetic;
mod jim_loop;
mod jim_source_stock;
mod lappend_;
mod namespace_;
mod package_;
mod regexp_;
mod source_;

use tcl_registry::{Placement, SpecCell, SpecSource, Surface};

/// Return Jim's Rust-authored command rows.
#[must_use]
pub fn jim_command_specs() -> Vec<tcl_registry::CommandSpec> {
    let mut specs = vec![
        catch_::jim_spec(),
        concat_::jim_spec(),
        error_::jim_spec(),
        expr_::jim_spec(),
        lappend_::jim_spec(),
        jim_loop::spec(),
        regexp_::jim_spec(),
        alias_::spec(),
        exists_::spec(),
        source_::jim_spec(),
    ];
    specs.extend(jim_arithmetic::specs());
    specs
}

/// Jim rows that preceded their Tcl counterparts in the original registry.
#[must_use]
pub fn jim_pre_command_specs() -> Vec<tcl_registry::CommandSpec> {
    vec![
        info_jim::spec(),
        interp::jim_spec(),
        namespace_::jim_spec(),
        package_::jim_spec(),
    ]
}

static HOOKS: tcl_registry::HookTable = tcl_registry::HookTable {
    native_jim_info: &[("info", info_jim::SUBCOMMANDS)],
    jim_class_recipe: Some(&jim_source_stock::RECIPE),
    ..tcl_registry::HookTable::EMPTY
};

/// Jim rows installed before Tcl to retain descriptor precedence.
pub static PRE_SURFACE: Surface = Surface {
    id: "jim-rust-pre",
    label: "Jim Tcl (preceding rows)",
    blurb: "Jim Tcl command rows preceding Tcl counterparts.",
    source_dir: "rust/tcl-dialect-jim/src",
    specs: SpecSource::Built(jim_pre_command_specs),
    placement: Placement::Base,
    views: &[],
    hooks: &tcl_registry::HookTable::EMPTY,
    document_grammar: None,
    in_universe: true,
    on_install: None,
    cell: SpecCell::new(),
};

/// Jim's Rust-authored command surface.
pub static SURFACE: Surface = Surface {
    id: "jim-rust",
    label: "Jim Tcl (Rust rows)",
    blurb: "Jim Tcl command rows authored in Rust.",
    source_dir: "rust/tcl-dialect-jim/src",
    specs: SpecSource::Built(jim_command_specs),
    placement: Placement::Base,
    views: &[],
    hooks: &HOOKS,
    document_grammar: None,
    in_universe: true,
    on_install: None,
    cell: SpecCell::new(),
};

#[cfg(test)]
fn install_test_surface() {
    static SURFACES: &[&tcl_registry::Surface] =
        &[&PRE_SURFACE, &tcl_dialect_tcl::SURFACE, &SURFACE];
    tcl_registry::install(SURFACES).expect("Jim test surfaces");
}

#[cfg(test)]
mod tests {
    #[test]
    fn rust_rows_and_recipe_are_installed_once() {
        super::install_test_surface();
        let before = super::PRE_SURFACE.specs();
        let after = super::SURFACE.specs();
        assert_eq!(
            before.iter().map(|spec| spec.name).collect::<Vec<_>>(),
            ["info", "interp", "namespace", "package"]
        );
        assert_eq!(
            after.iter().map(|spec| spec.name).collect::<Vec<_>>(),
            [
                "catch", "concat", "error", "expr", "lappend", "loop", "regexp", "alias", "exists",
                "source", "*", "+", "-", "/"
            ]
        );
        let recipe = tcl_registry::definer::SourceJimStockClassRecipe::installed().unwrap();
        assert_eq!(recipe.publications().len(), 13);
        assert_eq!(
            recipe.inheritance_dependencies(),
            &["lsort", "lmap", "info", "lindex", "split"]
        );
    }
}
