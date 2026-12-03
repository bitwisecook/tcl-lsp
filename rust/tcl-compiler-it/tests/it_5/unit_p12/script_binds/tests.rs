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

/// The shape the old top-level-`set` reading already answered, kept so a
/// rewrite cannot lose it.
#[test]
fn a_top_level_set_still_binds() {
    crate::install_surfaces();
    assert!(binds("set a 1\nputs $a", "a"));
    assert!(!binds("puts $a", "a"));
}

/// The #2117 body: three names, three spellings, none of them a
/// top-level `set`.
#[test]
fn a_nested_set_a_loop_variable_and_a_catch_operand_all_bind() {
    crate::install_surfaces();
    let body = "foreach it $items { set last $it }\ncatch {risky} err\nlist $last $err $it";
    for name in ["it", "last", "err"] {
        assert!(binds(body, name), "`{name}` is bound by this body");
    }
    assert!(!binds(body, "items"), "`items` is only read");
}

/// Depth, in both directions: a write far enough down is not found, which
/// is the conservative answer rather than a wrong one.
#[test]
fn nesting_is_followed_to_a_bound() {
    crate::install_surfaces();
    assert!(binds("if {1} { while {1} { set deep 1 } }", "deep"));
    let too_deep = "if {1} { if {1} { if {1} { if {1} { if {1} { if {1} { set x 1 } } } } } }";
    assert!(!binds(too_deep, "x"));
}

/// An array element write binds the array, as `normalise_var_name` reads
/// it everywhere else.
#[test]
fn an_array_element_write_binds_the_array() {
    crate::install_surfaces();
    assert!(binds("foreach k $ks { set map($k) 1 }\nparray map", "map"));
}

/// A definition body binds in the frame it will later run in, not in the
/// script that defines it — so the `$x` beside the `proc` is still a read
/// of the enclosing frame and must keep its finding. Descending into a
/// `BodyKind::Structural` body silenced it.
#[test]
fn a_definition_body_does_not_bind_in_the_defining_script() {
    crate::install_surfaces();
    assert!(!binds("proc p {} {set x 1}\nputs $x", "x"));
    assert!(!binds("namespace eval ns { set y 1 }\nputs $y", "y"));
    assert!(!binds("uplevel 1 { set z 1 }\nputs $z", "z"));
    // The same-frame bodies next to them still do bind.
    assert!(binds("if {1} { set a 1 }\nputs $a", "a"));
    assert!(binds("catch { set b 1 }\nputs $b", "b"));
}

/// A `foreach` variable list is a Tcl list, so one element may itself
/// contain whitespace. Splitting the word on spaces found neither
/// fragment.
#[test]
fn a_loop_variable_list_is_split_as_a_tcl_list() {
    crate::install_surfaces();
    assert!(binds("foreach {{first last}} $rows { }", "first last"));
    assert!(!binds("foreach {{first last}} $rows { }", "first"));
    // The ordinary spelling is unchanged.
    assert!(binds("foreach {k v} $pairs { }", "k"));
    assert!(binds("foreach {k v} $pairs { }", "v"));
}

/// A one-argument `set` reads its operand rather than binding it, so it
/// is a binding for nobody — but it *names* the variable, which is what
/// an opaque barrier body (`interp eval i {set y} 7`) needs: the name
/// belongs to the child interpreter, not to this frame.
#[test]
fn a_bare_name_read_is_not_a_binding() {
    crate::install_surfaces();
    assert!(!binds("set y", "y"));
}

/// How `name` is used in `proc f {} {body}` under Tcl 8.6 when the
/// procedure's CFG is analysed as a standalone script (its metadata context
/// set to `Standalone`, as a CFG built without a source owner is): the SSA
/// of that CFG is built through the public `build_ssa_with_config`.
/// `Some(true)` when the statement that reads it only quotes it (the word
/// owns the name, so the read is not of this frame), `Some(false)` when it
/// is a read of this frame, `None` when nothing reads it.
fn frame_use(body: &str, name: &str) -> Option<bool> {
    let registry = tcl_registry::model::ingress::static_context_for("tcl8.6").commands();
    let unit = tcl_compiler::compilation_unit::CompilationUnit::build_for(
        &format!("proc f {{}} {{\n{body}\n}}"),
        registry.facts(),
        false,
    );
    let function = unit.function("::f").expect("procedure body");
    let mut cfg = function.cfg.clone();
    cfg.facts.metadata_context =
        tcl_compiler::registry_invocation::OwnedInvocationMetadataContext::Standalone;
    let ssa = tcl_compiler::ssa::build_ssa_with_config(
        &cfg,
        registry.facts(),
        tcl_lexer::LexerConfig::for_profile(registry.profile()),
    );
    let symbol = ssa.var_symbol(name)?;
    ssa.blocks
        .values()
        .flat_map(|block| &block.statements)
        .find(|statement| {
            statement.uses.contains_key(&symbol) || statement.quoted_uses.contains(&symbol)
        })
        .map(|statement| statement.quoted_uses.contains(&symbol))
}

/// Whether `script` binds `name` for itself, observed publicly: the script
/// (followed by a read of `name`) is the braced word of an undescribed
/// command, whose read of a name the word binds is quoted (the word's own
/// local wherever it runs) rather than a read of this frame.
fn binds(script: &str, name: &str) -> bool {
    frame_use(&format!("mycmd {{\n{script}\nputs ${{{name}}}\n}}"), name) == Some(true)
}
