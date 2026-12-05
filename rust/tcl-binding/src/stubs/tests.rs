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

use super::directives::{parse_command_stub, parse_expr_stub, strip_tcl_lsp_prefix};
use super::*;
use tcl_lexer::Span;

#[test]
fn sidecar_stubs_load_nearest_dialect_bundle() {
    let root = std::env::temp_dir().join(format!(
        "tcl-lsp-sidecar-stubs-{}-{}",
        std::process::id(),
        std::thread::current().name().unwrap_or("test")
    ));
    let nested = root.join("src");
    std::fs::create_dir_all(&nested).unwrap();
    std::fs::write(
        root.join("tcl8.6.tcl.stubs"),
        "# package API\nstub db_eval {sql script:body} -barrier\n",
    )
    .unwrap();
    let file = nested.join("main.tcl");
    let (commands, exprs) = scan_sidecar_stubs(Some(file.to_str().unwrap()), "tcl8.6");
    assert_eq!(exprs.len(), 0);
    assert_eq!(commands.len(), 1);
    assert_eq!(commands[0].name, "db_eval");
    assert!(
        commands[0]
            .flags
            .contains(super::StubFlags::BARRIER)
    );
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn scan_stub_command_names_extracts_inline_stubs() {
    let src = "\
# tcl-lsp: stubs-begin
# tcl-lsp: stub my_cmd {arg1:var body:body} -loop
# tcl-lsp: stub my_eval {script:body} -barrier
# tcl-lsp: stubs-end
proc foo {} {}
";
    let names = scan_stub_command_names(src);
    assert!(names.contains("my_cmd"));
    assert!(names.contains("my_eval"));
    assert_eq!(names.len(), 2);
}

#[test]
fn scan_stub_command_names_ignores_outside_block() {
    let src = "\
# tcl-lsp: stub orphan_cmd {x:var}
# tcl-lsp: stubs-begin
# tcl-lsp: stub inside {x:var}
# tcl-lsp: stubs-end
# tcl-lsp: stub also_orphan {x:var}
";
    let names = scan_stub_command_names(src);
    assert!(names.contains("inside"));
    assert!(!names.contains("orphan_cmd"));
    assert!(!names.contains("also_orphan"));
}

#[test]
fn scan_stub_command_names_skips_expr_func_op_lines() {
    let src = "\
# tcl-lsp: stubs-begin
# tcl-lsp: stub expr-func sizeof 1
# tcl-lsp: stub expr-op contains 2
# tcl-lsp: stub regular_cmd {x:var}
# tcl-lsp: stubs-end
";
    let names = scan_stub_command_names(src);
    assert!(names.contains("regular_cmd"));
    assert!(!names.iter().any(|n| n.starts_with("expr-")));
}

#[test]
fn scan_stub_command_names_handles_multiple_blocks() {
    let src = "\
# tcl-lsp: stubs-begin
# tcl-lsp: stub a {x:var}
# tcl-lsp: stubs-end
proc foo {} {}
# tcl-lsp: stubs-begin
# tcl-lsp: stub b {y:var}
# tcl-lsp: stubs-end
";
    let names = scan_stub_command_names(src);
    assert!(names.contains("a"));
    assert!(names.contains("b"));
}

#[test]
fn scan_stub_command_names_empty_source() {
    let names = scan_stub_command_names("");
    assert_eq!(names.len(), 0);
}

// -- ``parse_command_stub`` + ``parse_expr_stub`` tests

fn cmd_stub(line: &str) -> Option<super::StubCommandDef> {
    let body = line.trim_start_matches('#').trim_start();
    let after_prefix = strip_tcl_lsp_prefix(body);
    let line_len = u32::try_from(line.len()).expect("test fixture fits in u32");
    parse_command_stub(after_prefix, Span::new(0, line_len))
}

fn expr_stub(line: &str) -> Option<(&'static str, String, u32)> {
    let body = line.trim_start_matches('#').trim_start();
    let after_prefix = strip_tcl_lsp_prefix(body);
    parse_expr_stub(after_prefix).map(|(k, n, a)| (k, n.to_string(), a))
}

#[test]
fn parse_command_stub_simple_command() {
    let stub = cmd_stub("# tcl-lsp: stub my_cmd {arg1 arg2}").unwrap();
    assert_eq!(stub.name, "my_cmd");
    assert_eq!(stub.args.len(), 2);
    assert_eq!(stub.args[0].name, "arg1");
    assert_eq!(stub.args[0].role, "value");
    assert_eq!(stub.args[1].name, "arg2");
}

#[test]
fn parse_command_stub_with_roles() {
    let stub =
        cmd_stub("# tcl-lsp: stub foreach_in_collection {varName:var collection body:body} -loop")
            .unwrap();
    assert_eq!(stub.name, "foreach_in_collection");
    assert_eq!(stub.args[0].role, "var");
    assert_eq!(stub.args[1].role, "value");
    assert_eq!(stub.args[2].role, "body");
    assert!(stub.flags.contains(super::StubFlags::LOOP));
    assert!(!stub.flags.contains(super::StubFlags::BARRIER));
}

#[test]
fn parse_command_stub_all_flags() {
    let stub =
        cmd_stub("# tcl-lsp: stub dangerous {script:body} -barrier -unsafe -mutator -scope_alias")
            .unwrap();
    assert!(stub.flags.contains(super::StubFlags::BARRIER));
    assert!(stub.flags.contains(super::StubFlags::UNSAFE));
    assert!(stub.flags.contains(super::StubFlags::MUTATOR));
    assert!(
        stub.flags
            .contains(super::StubFlags::SCOPE_ALIAS)
    );
    assert!(!stub.flags.contains(super::StubFlags::PURE));
    assert!(!stub.flags.contains(super::StubFlags::LOOP));
}

/// #2138: each stub flag lands on the catalogue field it names in the
/// declaration the document's command surface answers with.
#[test]
fn stub_flags_reach_their_declared_command_fields() {
    use tcl_registry::Traits;
    let declared = |flags: &str| {
        cmd_stub(&format!("# tcl-lsp: stub probe {{a}} {flags}"))
            .unwrap()
            .to_declared_command()
    };
    for (flag, traits) in [
        ("-barrier", Traits::CREATES_DYNAMIC_BARRIER),
        ("-loop", Traits::HAS_LOOP_BODY),
        ("-scope_alias", Traits::CREATES_SCOPE_ALIAS),
        ("-unsafe", Traits::UNSAFE.union(Traits::SAFE_INTERP_HIDDEN)),
        ("-mutator", Traits::READS_BEFORE_WRITE),
    ] {
        assert!(declared(flag).traits.contains(traits), "{flag}");
        assert!(!declared("").traits.contains(traits), "{flag}");
    }
    // `-pure` is the document's own statement, on the declaration's own
    // field rather than a trait (issue #1712).
    assert!(declared("-pure").pure && !declared("").pure);
    assert_ne!(declared("-mutator").side_effects, []);
    assert_eq!(declared("").side_effects, []);
}

#[test]
fn parse_command_stub_extension_flag() {
    let stub = cmd_stub("# tcl-lsp: stub pkga_calc {sub args} -extension -pure").unwrap();
    assert!(
        stub.flags
            .contains(super::StubFlags::EXTENSION)
    );
    assert!(stub.flags.contains(super::StubFlags::PURE));
    let plain = cmd_stub("# tcl-lsp: stub pkga_calc {sub args} -pure").unwrap();
    assert!(
        !plain
            .flags
            .contains(super::StubFlags::EXTENSION)
    );
    let sidecar = cmd_stub("stub pkga_calc {sub args} -extension").unwrap();
    assert!(
        sidecar
            .flags
            .contains(super::StubFlags::EXTENSION)
    );
}

#[test]
fn parse_command_stub_frame_effect() {
    use tcl_registry::model::DeclaredFrameEffect;
    let frame = |line: &str| cmd_stub(line).expect("a stub").frame;
    assert_eq!(
        frame("# tcl-lsp: stub db_query {sql}"),
        DeclaredFrameEffect::Unstated
    );
    assert_eq!(
        frame("# tcl-lsp: stub db_query {sql} -frame own"),
        DeclaredFrameEffect::Stated(None)
    );
    assert_eq!(
        frame("# tcl-lsp: stub db_query {sql} -pure -frame none"),
        DeclaredFrameEffect::Stated(None)
    );
    assert_eq!(
        frame("stub db_bind {spec} -frame caller"),
        DeclaredFrameEffect::Stated(Some(DeclaredFrameEffect::CALLER))
    );
    // The last word written wins; a word the grammar does not know, or
    // none at all, states nothing, as an unrecognised flag does.
    assert_eq!(
        frame("# tcl-lsp: stub db_bind {spec} -frame caller -frame own"),
        DeclaredFrameEffect::Stated(None)
    );
    assert_eq!(
        frame("# tcl-lsp: stub db_query {sql} -frame upvar"),
        DeclaredFrameEffect::Unstated
    );
    assert_eq!(
        frame("# tcl-lsp: stub db_query {sql} -frame"),
        DeclaredFrameEffect::Unstated
    );
    // The frame words are no flags of their own.
    let stub = cmd_stub("# tcl-lsp: stub db_query {sql} -frame own -pure").unwrap();
    assert_eq!(stub.flags, super::StubFlags::PURE);
    assert_eq!(
        stub.to_declared_command().frame_effect,
        DeclaredFrameEffect::Stated(None)
    );
}

#[test]
fn parse_command_stub_optional_args() {
    let stub = cmd_stub("# tcl-lsp: stub redirect {?-file? target body:body}").unwrap();
    assert!(stub.args[0].optional);
    assert_eq!(stub.args[0].name, "-file");
    assert!(!stub.args[1].optional);
}

#[test]
fn parse_command_stub_bare_format() {
    let stub = cmd_stub("stub get_cells {pattern:pattern} -pure").unwrap();
    assert_eq!(stub.name, "get_cells");
    assert!(stub.flags.contains(super::StubFlags::PURE));
}

#[test]
fn parse_command_stub_invalid_role_returns_none() {
    assert!(cmd_stub("# tcl-lsp: stub bad {arg:invalid_role}").is_none());
}

#[test]
fn parse_command_stub_not_a_stub_returns_none() {
    assert!(cmd_stub("# just a regular comment").is_none());
}

#[test]
fn multibyte_comment_before_keyword_length_does_not_panic() {
    // A non-ASCII byte (an em dash here) landing inside the
    // `tcl-lsp` / `stub` / `expr-func` / `expr-op` keyword's byte
    // length must simply not match, where a raw `s[..len]` slice
    // would panic. Each string below is crafted so the em
    // dash straddles the exact byte offset the check compares.
    assert!(cmd_stub("# st—b my_cmd {arg}").is_none());
    assert!(cmd_stub("# abcde—z not a stub").is_none());
    assert!(expr_stub("# st—b my_cmd {arg}").is_none());
    assert!(expr_stub("# tcl-lsp: stub expr-fun—c sizeof 1").is_none());
}

#[test]
fn parse_command_stub_empty_args() {
    let stub = cmd_stub("# tcl-lsp: stub no_args {} -pure").unwrap();
    assert_eq!(stub.args, [] as [crate::analyser::types::StubArgDef; 0]);
    assert!(stub.flags.contains(super::StubFlags::PURE));
}

#[test]
fn parse_command_stub_no_command_name_returns_none() {
    assert!(cmd_stub("# tcl-lsp: stub").is_none());
}

#[test]
fn parse_command_stub_unclosed_optional_marker() {
    // A ``?arg`` without closing ``?`` is treated as a
    // regular argument name.
    let stub = cmd_stub("# tcl-lsp: stub cmd {?arg}").unwrap();
    assert!(!stub.args[0].optional);
    assert_eq!(stub.args[0].name, "?arg");
}

#[test]
fn parse_command_stub_missing_brace_block_rejected() {
    // The ``{ARGS}`` block is required.
    assert!(cmd_stub("# tcl-lsp: stub bare_name").is_none());
}

#[test]
fn parse_expr_stub_func() {
    let (kind, name, arity) = expr_stub("# tcl-lsp: stub expr-func sizeof 1").unwrap();
    assert_eq!(kind, "function");
    assert_eq!(name, "sizeof");
    assert_eq!(arity, 1);
}

#[test]
fn parse_expr_stub_op() {
    let (kind, name, arity) = expr_stub("# tcl-lsp: stub expr-op contains 2").unwrap();
    assert_eq!(kind, "operator");
    assert_eq!(name, "contains");
    assert_eq!(arity, 2);
}

#[test]
fn parse_expr_stub_default_func_arity() {
    let (_, _, arity) = expr_stub("stub expr-func myfunc").unwrap();
    assert_eq!(arity, 1);
}

#[test]
fn parse_expr_stub_default_op_arity() {
    let (_, _, arity) = expr_stub("stub expr-op myop").unwrap();
    assert_eq!(arity, 2);
}

#[test]
fn parse_expr_stub_not_expr_returns_none() {
    assert!(expr_stub("stub get_cells {pattern:pattern}").is_none());
}

#[test]
fn scan_source_for_stubs_populates_args_and_flags() {
    let src = "\
# tcl-lsp: stubs-begin
# tcl-lsp: stub foreach_in_collection {varName:var collection body:body} -loop
# tcl-lsp: stub my_eval {script:body} -barrier
# tcl-lsp: stubs-end
proc foo {} {}
";
    let (cmds, exprs) = scan_source_for_stubs(src);
    assert_eq!(exprs, [] as [crate::analyser::types::StubExprDef; 0]);
    assert_eq!(cmds.len(), 2);
    let foreach = cmds
        .iter()
        .find(|c| c.name == "foreach_in_collection")
        .unwrap();
    assert!(foreach.flags.contains(super::StubFlags::LOOP));
    assert_eq!(foreach.args.len(), 3);
    assert_eq!(foreach.args[0].role, "var");
    assert_eq!(foreach.args[2].role, "body");
    let myeval = cmds.iter().find(|c| c.name == "my_eval").unwrap();
    assert!(
        myeval
            .flags
            .contains(super::StubFlags::BARRIER)
    );
    assert!(!myeval.flags.contains(super::StubFlags::LOOP));
}

#[test]
fn scan_source_for_stubs_carries_expr_arity() {
    let src = "\
# tcl-lsp: stubs-begin
# tcl-lsp: stub expr-func sizeof 3
# tcl-lsp: stub expr-op contains
# tcl-lsp: stubs-end
";
    let (_, exprs) = scan_source_for_stubs(src);
    assert_eq!(exprs.len(), 2);
    let sizeof = exprs.iter().find(|e| e.name == "sizeof").unwrap();
    assert_eq!(sizeof.kind, "function");
    assert_eq!(sizeof.arity, 3);
    let contains = exprs.iter().find(|e| e.name == "contains").unwrap();
    assert_eq!(contains.kind, "operator");
    assert_eq!(contains.arity, 2);
}

#[test]
fn scan_source_for_stubs_drops_invalid_role() {
    // The whole stub is dropped when any token uses an
    // unrecognised role.
    let src = "\
# tcl-lsp: stubs-begin
# tcl-lsp: stub good {arg:var}
# tcl-lsp: stub bad {arg:bogus}
# tcl-lsp: stubs-end
";
    let (cmds, _) = scan_source_for_stubs(src);
    assert_eq!(cmds.len(), 1);
    assert_eq!(cmds[0].name, "good");
}

#[test]
fn scan_source_for_stubs_handles_non_ascii_comments() {
    // A `#` comment opening with a multi-byte char would panic
    // `matches_marker`'s byte slicing (`s[..7]` splitting inside the
    // char). Boundary-safe `str::get` must simply not match.
    let src = "\
# ═══ banner ═══
# tcl-lsp: stubs-begin
# tcl-lsp: stub good {arg:var}
# tcl-lsp: stubs-end
";
    let (cmds, _) = scan_source_for_stubs(src);
    assert_eq!(cmds.len(), 1);
    assert_eq!(cmds[0].name, "good");
}
