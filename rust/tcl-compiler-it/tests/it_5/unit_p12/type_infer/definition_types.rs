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

//! How single statements type their definitions: `incr`, destructuring writers, `catch`, value assignments and nested command results.

use super::*;

/// End-to-end lattice checks for the registry-driven `VarWriteTyping`:
/// each destructuring writer types its side-effect target correctly,
/// distinct from its return type.
#[test]
fn var_write_typing_shapes_destructure_target_types() {
    use tcl_compiler::compilation_unit::CompilationUnit;
    // Helper: does any version of `name` carry a KNOWN type `t`?
    fn any_known(
        fu: &tcl_compiler::compilation_unit::FunctionUnit,
        name: &str,
        t: TclType,
    ) -> bool {
        fu.types.iter().any(|((sym, _), lat)| {
            fu.ssa.var_name(*sym) == name
                && lat.kind() == TypeKind::Known
                && lat.tcl_type() == Some(t)
        })
    }
    // Helper: is every version of `name` non-Known (OVERDEFINED/UNKNOWN)?
    fn none_known(fu: &tcl_compiler::compilation_unit::FunctionUnit, name: &str) -> bool {
        fu.types
            .iter()
            .filter(|((sym, _), _)| fu.ssa.var_name(*sym) == name)
            .all(|(_, lat)| lat.kind() != TypeKind::Known)
    }
    crate::install_surfaces();

    // `lassign` element target — OVERDEFINED, never List.
    let cu = CompilationUnit::build_for(
        "set p [list 1 2 3]\nlassign $p x",
        registry().facts(),
        false,
    );
    let fu = cu.function("::top").unwrap();
    assert!(
        none_known(fu, "x"),
        "lassign target must not carry a Known type: {:?}",
        fu.types
    );

    // `regexp` capture — OVERDEFINED, never Int (the match count).
    let cu = CompilationUnit::build_for("regexp {(.)} $s c", registry().facts(), false);
    let fu = cu.function("::top").unwrap();
    assert!(none_known(fu, "c"), "regexp capture must not be Known Int");
    // Over exact operands the route writes the capture: the
    // String it matched, still never the count.
    let cu = CompilationUnit::build_for("regexp {(.)} abc c", registry().facts(), false);
    let fu = cu.function("::top").unwrap();
    assert!(
        any_known(fu, "c", TclType::String) && !any_known(fu, "c", TclType::Int),
        "a written regexp capture is the String it matched: {:?}",
        fu.types
    );

    // `scan` target — OVERDEFINED (format-dependent), never Int.
    let cu = CompilationUnit::build_for("scan $s %s word", registry().facts(), false);
    let fu = cu.function("::top").unwrap();
    assert!(none_known(fu, "word"), "scan target must not be Known Int");
    // Over exact operands the route writes the conversion: the
    // String `%s` built, still never the count.
    let cu = CompilationUnit::build_for("scan hello %s word", registry().facts(), false);
    let fu = cu.function("::top").unwrap();
    assert!(
        any_known(fu, "word", TclType::String) && !any_known(fu, "word", TclType::Int),
        "a written scan target is the String its conversion built: {:?}",
        fu.types
    );

    // `binary scan` target (subcommand-level typing) — OVERDEFINED.
    let cu = CompilationUnit::build_for("binary scan $d a3 chars", registry().facts(), false);
    let fu = cu.function("::top").unwrap();
    assert!(
        none_known(fu, "chars"),
        "binary scan target must not be Known Int"
    );

    // `gets chan line` — Fixed(String): the target is the read line, a
    // String, not the character count the two-arg form returns.
    let cu = CompilationUnit::build_for("set ch stdin; gets $ch ::line", registry().facts(), false);
    let fu = cu.function("::top").unwrap();
    assert!(
        any_known(fu, "::line", TclType::String),
        "gets target must be Known String: {:?}; escaping {:?}; operations {:?}",
        fu.types,
        tcl_compiler::var_observability::analyse_var_observability(&fu.cfg, registry().facts())
            .escaping_var_names(),
        fu.ssa
            .blocks
            .values()
            .flat_map(|block| &block.statements)
            .map(|statement| (
                statement
                    .defs
                    .keys()
                    .map(|symbol| fu.ssa.var_name(*symbol))
                    .collect::<Vec<_>>(),
                &statement.may_defs,
                tcl_compiler::registry_invocation::resolved_statement_invocation(
                    registry().facts(),
                    None,
                    &statement.statement,
                )
                .map(|invocation| invocation.facts.operation),
            ))
            .collect::<Vec<_>>()
    );

    // `lpop listVar` — Fixed(List): the variable is left holding the
    // shortened list, not the popped element (String) it returns.
    let cu = CompilationUnit::build_for("set l [list 1 2 3]\nlpop l", registry().facts(), false);
    let fu = cu.function("::top").unwrap();
    assert!(
        any_known(fu, "l", TclType::List),
        "lpop target must be Known List, not the element return type: {:?}",
        fu.types
    );
}

/// `AssignValue` with a pure variable reference inherits the source type.
#[test]
fn assign_value_pure_var_ref_inherits_type() {
    use tcl_compiler::compilation_unit::CompilationUnit;
    crate::install_surfaces();
    let cu = CompilationUnit::build_for("set x 42\nset y $x", registry().facts(), false);
    let fu = cu.function("::top").unwrap();
    // x should be Int; y (which copies x) should also be Int.
    let x_is_int = fu
        .types
        .iter()
        .any(|((name, _), t)| fu.ssa.var_name(*name) == "x" && t.tcl_type() == Some(TclType::Int));
    let y_is_int = fu
        .types
        .iter()
        .any(|((name, _), t)| fu.ssa.var_name(*name) == "y" && t.tcl_type() == Some(TclType::Int));
    assert!(x_is_int, "expected x to be Int");
    assert!(y_is_int, "expected y to inherit Int type from x");
}

/// An aliased `set` (`interp alias {} myset {} set`) keeps its runtime
/// `Call` shape, but its single def takes the *value word's* intrep — the
/// canonical-command value-passthrough. `myset x 5` types x as Int, exactly
/// as `set x 5` would, rather than an opaque OVERDEFINED `Call`.
#[test]
fn aliased_set_call_types_def_from_value() {
    use tcl_compiler::compilation_unit::CompilationUnit;
    crate::install_surfaces();
    let cu = CompilationUnit::build_for(
        "interp alias {} myset {} set\nproc ::g {} { myset x 5\n return $x }",
        registry().facts(),
        false,
    );
    let fu = cu.function("::g").unwrap();
    let x_is_int = fu
        .types
        .iter()
        .any(|((name, _), t)| fu.ssa.var_name(*name) == "x" && t.tcl_type() == Some(TclType::Int));
    assert!(
        x_is_int,
        "aliased `myset x 5` should type x as Int (value passthrough): {:?}",
        fu.types
            .iter()
            .map(|((n, v), t)| (fu.ssa.var_name(*n), *v, t.to_string()))
            .collect::<Vec<_>>()
    );
}

/// `AssignValue` with a command substitution uses the command's return type.
#[test]
fn assign_value_command_sub_uses_return_type() {
    use tcl_compiler::compilation_unit::CompilationUnit;
    crate::install_surfaces();
    // `llength` returns Int per the registry.
    let cu = CompilationUnit::build_for(
        "set lst {a b c}\nset n [llength $lst]",
        registry().facts(),
        false,
    );
    let fu = cu.function("::top").unwrap();
    let n_is_int = fu
        .types
        .iter()
        .any(|((name, _), t)| fu.ssa.var_name(*name) == "n" && t.tcl_type() == Some(TclType::Int));
    assert!(n_is_int, "expected n to be Int (llength return type)");
}

#[test]
fn normal_result_representation_does_not_require_an_opcode() {
    use tcl_compiler::compilation_unit::CompilationUnit;
    crate::install_surfaces();
    let registry =
        CommandRegistry::build_default().project_for_profile(tcl_dialect::DialectProfile::irules());
    let source = "when HTTP_REQUEST {set input {a b}; set size [llength $input]}";
    let cu = CompilationUnit::build_for_profile(
        source,
        registry.facts(),
        false,
        tcl_dialect::DialectProfile::irules(),
    );
    let function = cu.function("::when::HTTP_REQUEST").expect("handler");
    assert!(
        function.types.iter().any(|((symbol, _), value)| {
            function.ssa.var_name(*symbol) == "size" && value.tcl_type() == Some(TclType::Int)
        }),
        "successful producer: {:?}",
        function.types
    );
    let shadow = CompilationUnit::build_for_profile(
        "proc llength {args} {return arbitrary}; when HTTP_REQUEST {set input {a b}; set size [llength $input]}",
        registry.facts(),
        false,
        tcl_dialect::DialectProfile::irules(),
    );
    let shadow = shadow.function("::when::HTTP_REQUEST").expect("handler");
    assert!(
        !shadow.types.iter().any(|((symbol, _), value)| {
            shadow.ssa.var_name(*symbol) == "size" && value.tcl_type() == Some(TclType::Int)
        }),
        "custom producer: {:?}",
        shadow.types
    );
}

/// The type the built unit gives the last definition of `name` in
/// `proc f {pipe} {body}` under Tcl 8.6; a definition the type map does not
/// hold is OVERDEFINED, as in the propagation pass.
fn last_def_type(body: &str, name: &str) -> TypeLattice {
    let registry = tcl_registry::model::ingress::static_context_for("tcl8.6").commands();
    let unit = tcl_compiler::compilation_unit::CompilationUnit::build_for(
        &format!("proc f {{pipe}} {{{body}}}"),
        registry.facts(),
        false,
    );
    let function = unit.function("::f").expect("procedure body");
    function
        .types
        .iter()
        .filter(|((symbol, _), _)| function.ssa.var_name(*symbol) == name)
        .max_by_key(|((_, version), _)| *version)
        .map_or_else(TypeLattice::overdefined, |(_, lattice)| lattice.clone())
}

#[test]
fn incr_infers_int() {
    crate::install_surfaces();
    assert_eq!(
        last_def_type("set n [lindex $pipe 0]; incr n", "n"),
        TypeLattice::of(TclType::Int)
    );
}

/// TP: `lassign $pipe a b` writes destructured list *elements*;
/// `lassign`'s own `return_type` (List — the *leftover* elements) must not
/// be broadcast onto the targets (FP-STY-04).
#[test]
fn lassign_destructure_defs_are_overdefined_not_command_return_type() {
    crate::install_surfaces();
    for name in ["a", "b"] {
        assert_eq!(
            last_def_type("lassign $pipe a b", name),
            TypeLattice::overdefined(),
            "{name}"
        );
    }
}

/// A *single*-target `lassign $point x` is typed by the registry's
/// `Destructured` typing too, not `lassign`'s `List` return type.
#[test]
fn lassign_single_destructure_def_is_overdefined_not_list() {
    crate::install_surfaces();
    assert_eq!(
        last_def_type("lassign $pipe x", "x"),
        TypeLattice::overdefined()
    );
}

/// TN control: `append` writes exactly one variable and shares its return
/// value with it, so it keeps the declared return type (`String`).
#[test]
fn single_def_command_still_uses_its_declared_return_type() {
    crate::install_surfaces();
    assert_eq!(
        last_def_type("append result $pipe", "result"),
        TypeLattice::of(TclType::String)
    );
}

/// A `try` that binds its handler's message and options must not broadcast
/// its return type onto them.
#[test]
fn unannotated_multi_def_call_stays_overdefined_not_return_type() {
    crate::install_surfaces();
    for name in ["result", "opts"] {
        assert_eq!(
            last_def_type("try {error $pipe} on error {result opts} {}", name),
            TypeLattice::overdefined(),
            "{name}"
        );
    }
}

/// The variables `catch` writes hold the script's result and options, not
/// the integer completion code it returns.
#[test]
fn a_catch_result_variable_is_overdefined_not_the_completion_code() {
    crate::install_surfaces();
    for (body, names) in [
        ("catch {foo $pipe} msg", vec!["msg"]),
        ("catch {foo $pipe} msg opts", vec!["msg", "opts"]),
    ] {
        for name in names {
            assert_eq!(
                last_def_type(body, name),
                TypeLattice::overdefined(),
                "{body}: {name}"
            );
        }
    }
}
