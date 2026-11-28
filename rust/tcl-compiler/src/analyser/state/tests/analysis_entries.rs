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

//! The analysis entries: retained inputs and overlays, suppression directives, pre-segmented, chunked and incremental analysis.

use super::*;

/// The composite-head split asks the shared owner where the
/// `${…}` name ends, so the dispatched variable and the word suffix move
/// with the release rather than always splitting at the first `}`.
///
/// The lexer merges `${ns}::setdef` into one `Var` token whose text is
/// `ns}::setdef`; a *pure* `${x}` arrives as `x`, its closer already
/// outside the span. Both shapes fall out of `braced_var_name_end`:
/// `Closed` is the composite case, `Unterminated` the pure one.
#[test]
fn split_braced_head_follows_the_release_close_rule() {
    let mut a = Analyser::new();

    // 9.x nests, so `${a{b}c}::setdef` dispatches on `a{b}c`.
    a.profile = tcl_registry::model::ingress::resolve_environment("tcl9.0").analyser_profile();
    assert_eq!(a.split_braced_head("ns}::setdef"), ("ns", "::setdef"));
    assert_eq!(a.split_braced_head("a{b}c}::setdef"), ("a{b}c", "::setdef"));
    // A pure `${…}` token has no closer inside its text: all name.
    assert_eq!(a.split_braced_head("a{b}c"), ("a{b}c", ""));
    assert_eq!(a.split_braced_head("x"), ("x", ""));
    // A simple `$obj` / `$ns::v` head is unchanged.
    assert_eq!(a.split_braced_head("ns::v"), ("ns::v", ""));

    // 8.x ends the name at the first literal `}`.
    a.profile = tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile();
    assert_eq!(a.split_braced_head("ns}::setdef"), ("ns", "::setdef"));
    assert_eq!(a.split_braced_head("a{b}c}::setdef"), ("a{b", "c}::setdef"));
}

#[test]
fn unavailable_overlay_is_retained_before_every_analysis_walk() {
    let overlay = u64::MAX;
    let source = "proc must_not_be_walked {} {set x 1}; must_not_be_walked";
    let commands = tcl_source::segment::segment_commands(source);
    let mut analyser = Analyser::new().with_pack_overlay(overlay);
    let missing = analyser
        .try_analysis_context()
        .expect_err("no registered overlay");
    assert_eq!(missing.overlay, overlay);
    let full = analyser.analyse(source, "tcl");
    let supplied = analyser.analyse_commands(source, &commands, "tcl", true);
    let (chunked, snapshots) = analyser.analyse_chunked(source, vec![commands.clone()], "tcl");
    assert!(snapshots.is_empty());
    let incremental = analyser.analyse_incremental(source, &commands, source, "tcl");
    let mut called = false;
    let per_item = analyser.analyse_per_item_with(source, "tcl", &mut |_| {
        called = true;
        unreachable!("an unavailable generation cannot dispatch a body")
    });
    assert!(!called);
    for result in vec![full, supplied, chunked, incremental, per_item].into_boxed_slice() {
        assert_eq!(result.analysis_context_unavailable.as_ref(), Some(&missing));
        assert!(result.resolved_input.is_none());
        assert!(result.all_procs.is_empty());
        assert_eq!(
            result.command_invocations,
            [] as [crate::signature_scan::types::SignatureCommandInvocation; 0]
        );
        assert_eq!(
            result.diagnostics,
            [] as [crate::analyser::types::Diagnostic; 0]
        );
        assert_eq!(
            result.global_scope.children,
            [] as [crate::analyser::types::Scope; 0]
        );
    }
}

#[test]
fn new_analyser_starts_at_global_scope_with_empty_state() {
    let a = Analyser::new();
    assert_eq!(a.result.global_scope.kind, ScopeKind::Global);
    assert_eq!(a.current_scope_path, [] as [usize; 0]);
    assert_eq!(&*a.source, "");
    assert_eq!(a.disabled_diagnostics.len(), 0);
    assert_eq!(a.conditional_depth, 0);
    assert_eq!(a.body_depth, 0);
    assert_eq!(a.last_comment, "");
    assert!(a.file_path.is_none());
    assert_eq!(a.command_aliases.len(), 0);
    assert_eq!(
        a.var_command_sites,
        [] as [crate::analyser::state::VarCommandSite; 0]
    );
    assert_eq!(
        a.cmd_command_sites,
        [] as [crate::analyser::state::CmdCommandSite; 0]
    );
    assert_eq!(a.const_strings.len(), 0);
    assert_eq!(a.regex_vars.len(), 0);
    assert!(a.builtin_names.is_none());
    assert!(a.builtin_dialect.is_none());
    assert!(a.current_event.is_none());
    assert_eq!(a.ensemble_namespaces.len(), 0);
    assert_eq!(a.objdefined_vars.len(), 0);
    assert!(!a.unresolved_commands_emitted);
}

#[test]
fn with_disabled_diagnostics_threads_through() {
    let disabled: HashSet<String> = ["W210", "W211"].iter().map(|s| (*s).to_string()).collect();
    let a = Analyser::with_disabled_diagnostics(disabled.clone());
    assert_eq!(a.disabled_diagnostics, disabled);
}

#[test]
fn default_constructs_via_new() {
    let a = Analyser::default();
    assert_eq!(a.current_scope_path.len(), 0);
    assert_eq!(a.body_depth, 0);
}

struct IncrLcg(u64);

impl IncrLcg {
    fn next_u32(&mut self) -> u32 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1);
        (self.0 >> 33) as u32
    }
}

#[test]
#[ignore = "seeded edit-storm oracle (350 edit/analyse pairs); the deterministic \
                incremental gates stay in CI — the *_incremental_matches_fresh* family \
                and per_item_corpus::per_item_matches_analyse_over_repo_samples; \
                run explicitly with --ignored"]
fn analyse_incremental_matches_full_under_fuzz() {
    // The acceptance gate: a random edit applied to a base document,
    // then `analyse_incremental` must produce a result observably
    // identical to a full `analyse` of the edited text — diagnostics,
    // procs, globals, and recorded command invocations all match.
    let bases = [
        "set x 1\nputs hi\nproc p {} { return 1 }\np\nset y 2\n",
        "namespace eval n {\n  variable v 1\n  proc q {} { return $v }\n}\nn::q\n",
        "if {$a} {\n  puts a\n} else {\n  puts b\n}\nset z 3\nfoo $undef\n",
        "proc add {a b} { return [expr {$a + $b}] }\nputs [add 1 2]\nset s {x y z}\n",
        "set i 0\nwhile {$i < 10} { incr i }\nputs done\n# trailing comment\n",
    ];
    let inserts = [
        "",
        "z",
        "puts Z\n",
        "set q 9\n",
        " ",
        "\n",
        "x",
        "proc r {} {}\n",
        "incr i\n",
        "1",
    ];
    let mut rng = IncrLcg(0xD1FF_ACE5_1234_9876);
    let mut checked = 0usize;
    for base in bases {
        let prev_cmds = tcl_source::segment::segment_commands(base);
        let blen = base.len();
        for _ in 0..70 {
            let mut s = (rng.next_u32() as usize) % (blen + 1);
            while !base.is_char_boundary(s) {
                s -= 1;
            }
            let mut e = s + (rng.next_u32() as usize) % (blen + 1 - s);
            while !base.is_char_boundary(e) {
                e += 1;
            }
            let ins = inserts[(rng.next_u32() as usize) % inserts.len()];
            let new = format!("{}{}{}", &base[..s], ins, &base[e..]);

            let mut af = Analyser::new();
            let full = af.analyse(&new, "tcl8.6");
            let mut ai = Analyser::new();
            let inc = ai.analyse_incremental(base, &prev_cmds, &new, "tcl8.6");
            assert_eq!(
                project_result(&inc),
                project_result(&full),
                "incremental != full for base {base:?} edit [{s},{e}) ins {ins:?} -> {new:?}",
            );
            checked += 1;
        }
    }
    assert!(checked > 300, "fuzz corpus too small: {checked}");
}
