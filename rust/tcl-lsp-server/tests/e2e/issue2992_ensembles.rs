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

//! Diagnostics for reconfigured ensemble dispatch (#2992).

use serde_json::{Value, json};

use crate::common::helpers::*;
use crate::common::{Lsp, unique_uri};

#[test]
fn dict_map_update_and_restore_c242() {
    let source = r"namespace eval ::probe {
    proc value {key} { return [list supplied $key] }
    namespace ensemble create -command ::probe::table -map {read ::probe::value}
}
namespace ensemble configure ::probe::table -map {renamed ::probe::value}
puts [list user [::probe::table renamed sample]]

puts [list builtin [namespace ensemble exists ::dict]]
set saved [namespace ensemble configure ::dict -map]
namespace ensemble configure ::dict -map [dict replace $saved audit_value ::probe::value]
puts [list added [dict audit_value sample] size [dict size {a 1}]]
namespace ensemble configure ::dict -map $saved
puts [list restored [catch {dict audit_value sample}]]
";
    let mut lsp = Lsp::tcl();
    for dialect in ["tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1"] {
        let diag = lsp.open_ready_lang(&unique_uri("tcl"), source, dialect);
        let unknown: Vec<_> = diag
            .iter()
            .filter(|diagnostic| diagnostic["code"].as_str() == Some("W001"))
            .map(|diagnostic| &diagnostic["range"]["start"])
            .collect();
        assert_eq!(
            unknown,
            [&serde_json::json!({"line": 12, "character": 33})],
            "{dialect}: the added subcommand must only warn after restoration"
        );
    }
}

#[test]
fn dict_map_query_keeps_installed_pairs_c242() {
    let source = r"proc ::value {tag key} { return [list $tag $key] }
set saved [namespace ensemble configure ::dict -map]
catch {dict alpha sample}
namespace ensemble configure ::dict -map [::dict repla $saved alpha {::value A} beta {::value B}]
namespace ensemble configure ::dict -map
if {0} {namespace ensemble configure ::dict -map $saved}
puts [list [dict alpha sample] [dict beta sample]]
namespace ensemble configure ::dict -map $saved
puts [list [catch {dict alpha sample}] [catch {dict beta sample}]]
";
    let mut lsp = Lsp::tcl();
    let diag = lsp.open_ready_lang(&unique_uri("tcl"), source, "tcl9.0");
    let unknown: Vec<_> = diag
        .iter()
        .filter(|diagnostic| diagnostic["code"].as_str() == Some("W001"))
        .map(|diagnostic| diagnostic["range"]["start"]["line"].as_u64().unwrap())
        .collect();
    assert_eq!(unknown, [2, 8, 8], "{diag:?}");
}

#[test]
fn dict_map_configure_uses_the_visible_builtin() {
    let source = r"proc ::value {key} { return $key }
set saved [namespace ensemble configure ::dict -map]
namespace eval ::probe { namespace ensemble configure dict -map [dict replace $::saved alpha ::value] }
dict alpha sample
namespace ensemble configure ::dict -map [::tcl::dict::replace $saved alpha ::value]
namespace eval ::probe { namespace ensemble configure dict -map $::saved }
catch {dict alpha sample}
namespace ensemble configure ::dict -map [::tcl::dict::replace $saved alpha ::value]
if {1} {namespace ensemble configure ::dict -map $saved}
catch {dict alpha sample}
";
    let mut lsp = Lsp::tcl();
    let diag = lsp.open_ready_lang(&unique_uri("tcl"), source, "tcl9.0");
    let unknown: Vec<_> = diag
        .iter()
        .filter(|diagnostic| diagnostic["code"].as_str() == Some("W001"))
        .map(|diagnostic| diagnostic["range"]["start"]["line"].as_u64().unwrap())
        .collect();
    assert_eq!(unknown, [6, 9], "{diag:?}");
}

#[test]
fn deferred_dict_map_does_not_hide_ambiguous_subcommand() {
    let source = r"proc ::value {key} { return $key }
proc setup {} { namespace ensemble configure ::dict -map {i ::value} }
catch {dict i sample}
";
    let mut lsp = Lsp::tcl();
    let diag = lsp.open_ready_lang(&unique_uri("tcl"), source, "tcl9.0");
    let ambiguous: Vec<_> = diag
        .iter()
        .filter(|diagnostic| diagnostic["code"].as_str() == Some("W145"))
        .map(|diagnostic| diagnostic["range"]["start"]["line"].as_u64().unwrap())
        .collect();
    assert_eq!(ambiguous, [2], "{diag:?}");
}

#[test]
fn dict_map_respects_explicit_ensemble_subcommands() {
    let source = r"proc ::value {key} { return $key }
set saved [namespace ensemble configure ::dict -map]
namespace ensemble configure ::dict -map [dict replace $saved alpha ::value]
dict alpha sample
namespace ensemble configure ::dict -subcommands {size}
namespace ensemble configure ::dict -subcommands
catch {dict alpha sample}
namespace ensemble configure ::dict -map [::tcl::dict::replace $saved beta ::value]
catch {dict beta sample}
namespace ensemble configure ::dict -subcommands {}
dict beta sample
namespace ensemble configure ::dict -map $saved
catch {dict beta sample}
";
    let mut lsp = Lsp::tcl();
    let diag = lsp.open_ready_lang(&unique_uri("tcl"), source, "tcl9.0");
    let unknown: Vec<_> = diag
        .iter()
        .filter(|diagnostic| diagnostic["code"].as_str() == Some("W001"))
        .map(|diagnostic| diagnostic["range"]["start"]["line"].as_u64().unwrap())
        .collect();
    assert_eq!(unknown, [6, 8, 12], "{diag:?}");
}

#[test]
fn expanded_ensemble_configuration_expires_dict_map_evidence() {
    let source = r"proc ::value {key} { return $key }
set saved [namespace ensemble configure ::dict -map]
namespace ensemble configure ::dict -map [dict replace $saved alpha ::value]
dict alpha sample
namespace ensemble configure ::dict -map $saved {*}{}
catch {dict alpha sample}
namespace ensemble configure ::dict -map [::tcl::dict::replace $saved alpha ::value]
dict alpha sample
set options [list -map $saved]
namespace ensemble configure ::dict {*}$options
catch {dict alpha sample}
";
    let mut lsp = Lsp::tcl();
    let diag = lsp.open_ready_lang(&unique_uri("tcl"), source, "tcl9.0");
    let unknown: Vec<_> = diag
        .iter()
        .filter(|diagnostic| diagnostic["code"].as_str() == Some("W001"))
        .map(|diagnostic| diagnostic["range"]["start"]["line"].as_u64().unwrap())
        .collect();
    assert_eq!(unknown, [5, 10], "{diag:?}");
}

#[test]
fn abbreviated_ensemble_configuration_sets_and_queries_the_dict_map() {
    let source = r"proc ::value {key} { return $key }
set saved [namespace ensemble configure ::dict -map]
namespace ensemble configure ::dict -map [dict replace $saved alpha ::value]
namespace ensemble configure ::dict -map {*}{ }
dict alpha sample
namespace ensemble configure ::dict -sub {size}
catch {dict alpha sample}
namespace ensemble conf ::dict -sub {}
dict alpha sample
namespace ensemble conf ::dict -ma $saved
catch {dict alpha sample}
";
    let mut lsp = Lsp::tcl();
    let diag = lsp.open_ready_lang(&unique_uri("tcl"), source, "tcl9.0");
    let unknown: Vec<_> = diag
        .iter()
        .filter(|diagnostic| diagnostic["code"].as_str() == Some("W001"))
        .map(|diagnostic| diagnostic["range"]["start"]["line"].as_u64().unwrap())
        .collect();
    assert_eq!(unknown, [6, 10], "{diag:?}");
}

#[test]
fn ensemble_parameters_change_dict_map_dispatch() {
    let source = r"proc ::value {key} { return $key }
set saved [namespace ensemble configure ::dict -map]
namespace ensemble configure ::dict -map [dict replace $saved alpha ::value]
namespace ensemble configure ::dict -parameters {param}
catch {dict alpha sample}
namespace ensemble configure ::dict -parameters {}
dict alpha sample
namespace ensemble configure ::dict -map $saved
catch {dict alpha sample}
";
    let mut lsp = Lsp::tcl();
    let diag = lsp.open_ready_lang(&unique_uri("tcl"), source, "tcl9.0");
    let unknown: Vec<_> = diag
        .iter()
        .filter(|diagnostic| diagnostic["code"].as_str() == Some("W001"))
        .map(|diagnostic| diagnostic["range"]["start"]["line"].as_u64().unwrap())
        .collect();
    assert_eq!(unknown, [4, 8], "{diag:?}");
}

#[test]
fn redirected_dict_replace_does_not_prove_map_keys() {
    let source = r"proc ::replacement {args} { return {size ::tcl::dict::size} }
proc ::value {key} { return $key }
set saved [namespace ensemble configure ::dict -map]
namespace ensemble configure ::dict -map {replace ::replacement}
namespace ensemble configure ::dict -map [dict replace {} alpha ::value]
catch {dict alpha sample}
namespace ensemble configure ::dict -map [::tcl::dict::replace $saved alpha ::value]
dict alpha sample
namespace ensemble configure ::dict -map $saved
catch {dict alpha sample}
namespace ensemble configure ::dict -map [::tcl::dict::replace $saved replace ::replacement]
namespace ensemble configure ::dict -map [dict repla {} beta ::value]
catch {dict beta sample}
namespace ensemble configure ::dict -map {replace ::replacement}
namespace ensemble configure ::dict -map {} -map [dict replace {} gamma ::value]
catch {dict gamma sample}
";
    let mut lsp = Lsp::tcl();
    let diag = lsp.open_ready_lang(&unique_uri("tcl"), source, "tcl9.0");
    let unknown: Vec<_> = diag
        .iter()
        .filter(|diagnostic| diagnostic["code"].as_str() == Some("W001"))
        .map(|diagnostic| diagnostic["range"]["start"]["line"].as_u64().unwrap())
        .collect();
    assert_eq!(unknown, [5, 9, 12, 15], "{diag:?}");
}

#[test]
fn opaque_dict_dispatch_does_not_prove_map_keys() {
    let source = r"proc ::replacement {args} { return {size ::tcl::dict::size} }
proc ::dict_unknown {args} { return {::replacement} }
proc ::value {key} { return $key }
set redirects {replace ::replacement}
namespace ensemble configure ::dict -map $redirects
namespace ensemble configure ::dict -map [dict replace {} alpha ::value]
catch {dict alpha sample}
namespace ensemble configure ::dict -map [::tcl::dict::replace $redirects beta ::value]
dict beta sample
namespace ensemble configure ::dict -map [dict replace {} gamma ::value]
catch {dict gamma sample}
namespace ensemble configure ::dict -map {size ::tcl::dict::size} -unknown ::dict_unknown
namespace ensemble configure ::dict -map [dict replace {} delta ::value]
namespace ensemble configure ::dict -unknown {}
catch {dict delta sample}
";
    let mut lsp = Lsp::tcl();
    let diag = lsp.open_ready_lang(&unique_uri("tcl"), source, "tcl9.0");
    let unknown: Vec<_> = diag
        .iter()
        .filter(|diagnostic| diagnostic["code"].as_str() == Some("W001"))
        .map(|diagnostic| diagnostic["range"]["start"]["line"].as_u64().unwrap())
        .collect();
    assert_eq!(unknown, [6, 10, 14], "{diag:?}");
}

#[test]
fn unproven_dict_prefix_does_not_prove_map_keys() {
    let source = r"proc ::replacement {args} { return {size ::tcl::dict::size} }
proc ::dict_unknown {args} { return {::replacement} }
proc ::value {key} { return $key }
namespace ensemble configure ::dict -prefixes 0 -unknown ::dict_unknown
namespace ensemble configure ::dict -map [dict repla {} alpha ::value]
namespace ensemble configure ::dict -unknown {}
catch {dict alpha sample}
";
    let mut lsp = Lsp::tcl();
    let diag = lsp.open_ready_lang(&unique_uri("tcl"), source, "tcl9.0");
    let unknown: Vec<_> = diag
        .iter()
        .filter(|diagnostic| diagnostic["code"].as_str() == Some("W001"))
        .map(|diagnostic| diagnostic["range"]["start"]["line"].as_u64().unwrap())
        .collect();
    assert_eq!(unknown, [6], "{diag:?}");
}

#[test]
fn unproven_dict_backing_does_not_prove_map_keys() {
    let source = r"proc ::value {key} { return $key }
rename ::tcl::dict::replace ::original
proc ::tcl::dict::replace {args} { return {size ::tcl::dict::size} }
namespace ensemble configure ::dict -map [dict replace {} alpha ::value]
catch {dict alpha sample}
";
    let mut lsp = Lsp::tcl();
    let diag = lsp.open_ready_lang(&unique_uri("tcl"), source, "tcl9.0");
    let unknown: Vec<_> = diag
        .iter()
        .filter(|diagnostic| diagnostic["code"].as_str() == Some("W001"))
        .map(|diagnostic| diagnostic["range"]["start"]["line"].as_u64().unwrap())
        .collect();
    assert_eq!(unknown, [4], "{diag:?}");
}

#[test]
fn nested_ensemble_setter_updates_dict_map_evidence() {
    let source = r"proc ::value {key} { return $key }
set saved [namespace ensemble configure ::dict -map]
namespace ensemble configure ::dict -map [dict replace $saved alpha ::value]
set queried [namespace ensemble configure ::dict -map]
set skipped [expr {0 && [namespace ensemble configure ::dict -map $saved]}]
dict alpha sample
set ignored [namespace ensemble configure ::dict -map $saved]
catch {dict alpha sample}
set reinstalled [namespace ensemble configure ::dict -map [::tcl::dict::replace $saved alpha ::value]]
set observed [dict alpha sample]
set final [namespace ensemble configure ::dict -map $saved]
catch {dict alpha sample}
";
    let mut lsp = Lsp::tcl();
    let diag = lsp.open_ready_lang(&unique_uri("tcl"), source, "tcl9.0");
    let unknown: Vec<_> = diag
        .iter()
        .filter(|diagnostic| diagnostic["code"].as_str() == Some("W001"))
        .map(|diagnostic| diagnostic["range"]["start"]["line"].as_u64().unwrap())
        .collect();
    assert_eq!(unknown, [7, 11], "{diag:?}");
}

#[test]
fn non_guaranteed_body_does_not_install_dict_map_keys_c347() {
    let setter = "namespace ensemble configure ::dict -map [dict replace [namespace ensemble configure ::dict -map] beta ::value]";
    let mut lsp = Lsp::tcl();
    let mut missing = Vec::new();
    for (command, suffix) in [
        ("after idle", ""),
        ("after 0", ""),
        ("fileevent stdin readable", ""),
        ("time", " 0"),
        ("time", " -1"),
        ("time", " $::argc"),
        ("foreach item $::argv", ""),
    ] {
        let source = format!(
            "proc ::value {{k}} {{ return $k }}\n{command} {{{setter}}}{suffix}\nputs [dict beta x]\n"
        );
        let diagnostics = lsp.open_ready_lang(&unique_uri("tcl"), &source, "tcl9.0");
        if !diagnostics.iter().any(|diagnostic| {
            diagnostic["code"].as_str() == Some("W001")
                && diagnostic["range"]["start"] == serde_json::json!({"line": 2, "character": 11})
        }) {
            missing.push(command);
        }
    }
    assert!(missing.is_empty(), "missing W001 for {missing:?}");
}

#[test]
fn non_guaranteed_body_does_not_clear_dict_restrictions_c347() {
    let mut lsp = Lsp::tcl();
    let mut missing = Vec::new();
    for (option, value) in [("-subcommands", "size"), ("-parameters", "param")] {
        for (command, suffix) in [
            ("after idle", ""),
            ("fileevent stdin readable", ""),
            ("time", " 0"),
            ("foreach item $::argv", ""),
        ] {
            let source = format!(
                "proc ::value {{k}} {{ return $k }}\n\
                 set saved [namespace ensemble configure ::dict -map]\n\
                 namespace ensemble configure ::dict -map [dict replace $saved alpha ::value]\n\
                 namespace ensemble configure ::dict {option} {{{value}}}\n\
                 {command} {{namespace ensemble configure ::dict {option} {{}}}}{suffix}\n\
                 puts [dict alpha x]\n"
            );
            let diagnostics = lsp.open_ready_lang(&unique_uri("tcl"), &source, "tcl9.0");
            if !diagnostics.iter().any(|diagnostic| {
                diagnostic["code"].as_str() == Some("W001")
                    && diagnostic["range"]["start"]
                        == serde_json::json!({"line": 5, "character": 11})
            }) {
                missing.push((option, command));
            }
        }
    }
    assert!(missing.is_empty(), "missing W001 for {missing:?}");
}

#[test]
fn time_with_positive_count_installs_dict_map_keys_c347() {
    let setter = "namespace ensemble configure ::dict -map [dict replace [namespace ensemble configure ::dict -map] beta ::value]";
    let mut lsp = Lsp::tcl();
    for suffix in ["", " 1", " 0x2", " 010"] {
        let source = format!(
            "proc ::value {{k}} {{ return $k }}\ntime {{{setter}}}{suffix}\nputs [dict beta x]\n"
        );
        let diagnostics = lsp.open_ready_lang(&unique_uri("tcl"), &source, "tcl9.0");
        assert!(
            diagnostics
                .iter()
                .all(|d| d["code"].as_str() != Some("W001")),
            "{suffix:?}: {diagnostics:?}"
        );
    }
}

#[test]
fn skipped_time_body_preserves_existing_dict_keys_c347() {
    let source = r"proc ::value {k} {return $k}
set saved [namespace ensemble configure ::dict -map]
namespace ensemble configure ::dict -map [dict replace $saved alpha ::value]
time {namespace ensemble configure ::dict -map $saved} 0
set timing [time {namespace ensemble configure ::dict -map $saved} -1]
puts [dict alpha x]
";
    let mut lsp = Lsp::tcl();
    let diagnostics = lsp.open_ready_lang(&unique_uri("tcl"), source, "tcl9.0");
    assert!(
        diagnostics
            .iter()
            .all(|d| d["code"].as_str() != Some("W001")),
        "{diagnostics:?}"
    );
}

#[test]
fn definitely_selected_body_clears_dict_restrictions_c347() {
    let mut lsp = Lsp::tcl();
    for (option, value) in [("-subcommands", "size"), ("-parameters", "param")] {
        let source = format!(
            "proc ::value {{k}} {{return $k}}\n\
             set saved [namespace ensemble configure ::dict -map]\n\
             namespace ensemble configure ::dict -map [dict replace $saved alpha ::value]\n\
             namespace ensemble configure ::dict {option} {{{value}}}\n\
             if {{1}} {{namespace ensemble configure ::dict {option} {{}}}}\n\
             puts [dict alpha x]\n"
        );
        let diagnostics = lsp.open_ready_lang(&unique_uri("tcl"), &source, "tcl9.0");
        assert!(
            diagnostics
                .iter()
                .all(|d| d["code"].as_str() != Some("W001")),
            "{option}: {diagnostics:?}"
        );
    }
}

#[test]
fn eager_substitution_in_deferred_registration_installs_dict_keys_c347() {
    let source = r"proc ::value {k} {return $k}
set saved [namespace ensemble configure ::dict -map]
after idle [list set ::result [namespace ensemble configure ::dict -map [dict replace $saved alpha ::value]]]
puts [dict alpha x]
";
    let mut lsp = Lsp::tcl();
    let diagnostics = lsp.open_ready_lang(&unique_uri("tcl"), source, "tcl9.0");
    assert!(
        diagnostics
            .iter()
            .all(|d| d["code"].as_str() != Some("W001")),
        "{diagnostics:?}"
    );
}

const TOOL: &str = "namespace eval tool {\n    proc work {} { return w }\n    namespace export wo*\n    namespace ensemble create\n}\n";

/// `(document, line, character)` of every edit in a rename result.
pub(crate) fn edit_sites(result: &Value) -> Vec<(String, u64, u64)> {
    let mut sites: Vec<_> = rename_edits(result)
        .into_iter()
        .flat_map(|(uri, edits)| {
            edits.into_iter().map(move |edit| {
                let start = &edit["range"]["start"];
                (
                    uri.clone(),
                    start["line"].as_u64().unwrap(),
                    start["character"].as_u64().unwrap(),
                )
            })
        })
        .collect();
    sites.sort();
    sites
}

pub(crate) fn reference_sites(result: &Value) -> Vec<(String, u64, u64)> {
    let mut sites: Vec<_> = locations(result)
        .into_iter()
        .map(|l| {
            let start = &l.range["start"];
            (
                l.uri.clone(),
                start["line"].as_u64().unwrap(),
                start["character"].as_u64().unwrap(),
            )
        })
        .collect();
    sites.sort();
    sites
}

/// The call at `call` and the `work` declaration at `decl` are one symbol:
/// each finds the other, and renaming either rewrites both. `job` does not
/// match `wo*`, so that rename is refused.
fn assert_one_symbol(source: &str, decl: (u32, u32), call: (u32, u32)) {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    lsp.open_ready(&uri, source);
    let mut want = [decl, call];
    want.sort_unstable();
    let sites: Vec<_> = want
        .iter()
        .map(|&(line, ch)| (uri.clone(), u64::from(line), u64::from(ch)))
        .collect();
    let definition = lsp.definition(&uri, call.0, call.1);
    assert_eq!(
        reference_sites(&definition),
        [(uri.clone(), u64::from(decl.0), u64::from(decl.1))],
        "{source}"
    );
    for (line, ch) in want {
        let found = lsp.references(&uri, line, ch, true);
        assert_eq!(reference_sites(&found), sites, "{source}");
        let renamed = lsp.rename(&uri, line, ch, "worker");
        assert_eq!(edit_sites(&renamed), sites, "{source}");
        let refused = lsp.rename_error(&uri, line, ch, "job");
        assert!(
            refused.to_string().contains("namespace export wo*"),
            "{source}: {refused}"
        );
    }
}

/// tclsh 8.5.19 to 9.1.0 print `w`: the file has loaded when `main` runs.
#[test]
fn a_body_written_above_the_ensemble_calls_it_c203() {
    let source = format!("proc main {{}} {{ tool work }}\n{TOOL}puts [main]\n");
    assert_one_symbol(&source, (2, 9), (0, 20));
}

/// tclsh 8.5.19 to 9.1.0 print `w`: there is no `::tool::tool`, so the call
/// reaches `::tool`.
#[test]
fn a_namespace_calls_its_own_ensemble_c209() {
    let source = format!("{TOOL}proc tool::main {{}} {{ tool work }}\nputs [tool::main]\n");
    assert_one_symbol(&source, (1, 9), (5, 26));
}

/// tclsh 8.5.19 to 9.1.0 print `w`: nothing calls `reset`.
#[test]
fn an_uncalled_export_clear_keeps_the_ensemble_c210() {
    let source = format!(
        "{TOOL}proc reset {{}} {{ namespace eval tool {{ namespace export -clear }} }}\nputs [tool work]\n"
    );
    assert_one_symbol(&source, (1, 9), (6, 11));
}

/// Loading both files in order prints `w` under tclsh 8.5.19 to 9.1.0, and
/// after `work` becomes `job` in both, `tool job` is an unknown subcommand.
#[test]
fn an_ensemble_call_in_another_file_c202() {
    let mut lsp = Lsp::tcl();
    let (a, b) = (unique_uri("tcl"), unique_uri("tcl"));
    lsp.open_ready(&a, TOOL);
    lsp.open_ready(&b, "puts [tool work]\n");
    let mut sites = vec![(a.clone(), 1, 9), (b.clone(), 0, 11)];
    sites.sort();
    let definition = lsp.definition(&b, 0, 12);
    assert_eq!(reference_sites(&definition), [(a.clone(), 1, 9)]);
    for (uri, line, ch) in [(&a, 1, 9), (&b, 0, 12)] {
        let found = lsp.references(uri, line, ch, true);
        assert_eq!(reference_sites(&found), sites, "from {uri}");
        let renamed = lsp.rename(uri, line, ch, "worker");
        assert_eq!(edit_sites(&renamed), sites, "from {uri}");
        let refused = lsp.rename_error(uri, line, ch, "job");
        assert!(
            refused.to_string().contains("namespace export wo*"),
            "from {uri}: {refused}"
        );
    }
}

/// A `-map` key is a name of its own: the call is a reference, and a rename
/// of the proc leaves it alone.
#[test]
fn a_mapped_ensemble_call_in_another_file_c202() {
    let mut lsp = Lsp::tcl();
    let (a, b) = (unique_uri("tcl"), unique_uri("tcl"));
    lsp.open_ready(
        &a,
        "namespace eval tool {\n    proc work {} { return w }\n    namespace ensemble create -map {work ::tool::work}\n}\n",
    );
    lsp.open_ready(&b, "puts [tool work]\n");
    let definition = lsp.definition(&b, 0, 12);
    assert_eq!(reference_sites(&definition), [(a.clone(), 1, 9)]);
    let found = lsp.references(&a, 1, 9, true);
    assert!(reference_sites(&found).contains(&(b.clone(), 0, 11)));
    for (uri, line, ch) in [(&a, 1, 9), (&b, 0, 12)] {
        let renamed = lsp.rename(uri, line, ch, "job");
        assert_eq!(
            edit_sites(&renamed),
            [(a.clone(), 1, 9), (a.clone(), 2, 41)],
            "from {uri}"
        );
    }
}

/// The literal export word and the ensemble are in files of their own. tclsh
/// 8.5.19 to 9.1.0 print `w` before and after `work` becomes `job`.
#[test]
fn a_rename_rewrites_the_export_word_of_another_file_c202() {
    let mut lsp = Lsp::tcl();
    let uris: Vec<String> = (0..4).map(|_| unique_uri("tcl")).collect();
    let sources = [
        "namespace eval tool { proc work {} { return w } }\n",
        "namespace eval tool { namespace export work }\n",
        "namespace eval tool { namespace ensemble create }\n",
        "puts [tool work]\n",
    ];
    for (uri, source) in uris.iter().zip(sources) {
        lsp.open_ready(uri, source);
    }
    let mut want = vec![
        (uris[0].clone(), 0, 27),
        (uris[1].clone(), 0, 39),
        (uris[3].clone(), 0, 11),
    ];
    want.sort();
    for (uri, ch) in [(&uris[0], 27), (&uris[3], 12)] {
        let renamed = lsp.rename(uri, 0, ch, "job");
        assert_eq!(edit_sites(&renamed), want, "from {uri}");
    }
}

/// A rename sent straight after an edit writes to the text as edited, wherever
/// the cursor is and whichever file creates the ensemble.
#[test]
fn a_rename_straight_after_an_edit_finds_the_export_word_c202() {
    const HERE: &str = "namespace eval e {namespace export helper; namespace ensemble create; proc helper {} {return 1}}\nputs [e helper]\nputs [e::helper]\n";
    const ELSEWHERE: &str = "namespace eval e {namespace export helper; proc helper {} {return 1}}\nputs [e helper]\nputs [e::helper]\n";
    let mut lsp = Lsp::tcl();
    for (source, ensemble) in [
        (HERE, ""),
        (ELSEWHERE, "namespace eval e {namespace ensemble create}\n"),
    ] {
        let decl = u32::try_from(source.find("proc helper").unwrap() + 5).unwrap();
        for (line, ch) in [(2, decl), (3, 8), (4, 9)] {
            let other = unique_uri("tcl");
            lsp.open_ready(&other, ensemble);
            let uri = unique_uri("tcl");
            lsp.open_ready(&uri, source);
            let edit = json!([{
                "range": {
                    "start": { "line": 0, "character": 0 },
                    "end": { "line": 0, "character": 0 },
                },
                "text": "# a comment line\nset unrelated 1\n",
            }]);
            lsp.change_document(&uri, 2, edit);
            let renamed = lsp.rename(&uri, line, ch, "fresh");
            let want = [(2, 35), (2, u64::from(decl)), (3, 8), (4, 6)]
                .map(|(line, ch)| (uri.clone(), line, ch));
            assert_eq!(edit_sites(&renamed), want, "from {line}:{ch} of\n{source}");
            lsp.close_document(&uri);
            lsp.close_document(&other);
        }
    }
}

/// The proc and a call of it share a file, and the ensemble is in another.
/// tclsh 8.5.19 to 9.1.0 print `w` twice before and after the renames.
#[test]
fn a_call_beside_the_proc_through_an_ensemble_elsewhere_c202() {
    let mut lsp = Lsp::tcl();
    let (a, b) = (unique_uri("tcl"), unique_uri("tcl"));
    lsp.open_ready(
        &b,
        "namespace eval tool {\nnamespace export work\nnamespace ensemble create -map {go ::tool::work}\n}\n\
         namespace eval kit {\nnamespace export work\nnamespace ensemble create\n}\n",
    );
    let source = "proc kit::work {} { return w }\nproc tool::work {} { return w }\nputs [kit work]\nputs [tool go]\n";
    lsp.open_ready(&a, source);
    let found = lsp.references(&a, 0, 11, true);
    assert_eq!(
        reference_sites(&found),
        [(a.clone(), 0, 5), (a.clone(), 2, 10)]
    );
    let mut want = vec![(a.clone(), 0, 5), (a.clone(), 2, 10), (b.clone(), 5, 17)];
    want.sort();
    for (line, ch) in [(0, 11), (2, 11)] {
        let renamed = lsp.rename(&a, line, ch, "job");
        assert_eq!(edit_sites(&renamed), want, "from {line}:{ch}");
    }
    // The key of a `-map` is no spelling of the command.
    let found = lsp.references(&a, 1, 12, true);
    assert!(reference_sites(&found).contains(&(a.clone(), 3, 11)));
    let renamed = lsp.rename(&a, 1, 12, "job");
    assert_eq!(
        edit_sites(&renamed)
            .iter()
            .filter(|(uri, ..)| *uri == a)
            .collect::<Vec<_>>(),
        [&(a.clone(), 1, 5)]
    );
    // The word `::tool::work` in the `-map` is a reference too.
    for lens in lsp.code_lens(&a).as_array().unwrap() {
        let resolved = lsp.code_lens_resolve(lens.clone());
        let count = if resolved["data"]["qname"] == "::tool::work" {
            "2 references"
        } else {
            "1 reference"
        };
        assert_eq!(resolved["command"]["title"], count, "{resolved}");
    }
}

/// A procedure body runs after the file that sources it has made the
/// ensemble; a call at load level runs before. tclsh 8.6.18 and 9.0.4 print
/// `111` for `main.tcl`.
#[test]
fn a_body_calls_the_ensemble_of_the_file_that_sources_it_3539() {
    let root = std::env::temp_dir().join(format!("tcl-lsp-e2e-3539-{}", std::process::id()));
    std::fs::create_dir_all(&root).expect("create workspace root");
    let lib_src = "namespace eval e {proc helper {} {return 1}; proc w {} {return [e helper]}}\n\
                   proc out {} {return [e helper][::e::helper]}\n\
                   catch {e helper}\n";
    let main_src = "source lib.tcl\n\
                    namespace eval e {namespace export helper; namespace ensemble create}\n\
                    puts [e::w][out]\n";
    let uri = |name: &str| format!("file://{}", root.join(name).to_string_lossy());
    let (lib, main) = (uri("lib.tcl"), uri("main.tcl"));
    std::fs::write(root.join("lib.tcl"), lib_src).expect("write lib.tcl");
    std::fs::write(root.join("main.tcl"), main_src).expect("write main.tcl");
    let mut lsp = Lsp::at_workspace_root(&root);
    lsp.open_ready(&lib, lib_src);
    lsp.open_ready(&main, main_src);
    let want = [
        (lib.clone(), 0, 23),
        (lib.clone(), 0, 66),
        (lib.clone(), 1, 23),
        (lib.clone(), 1, 31),
        (main.clone(), 1, 35),
    ];
    let from: Vec<_> = [(0, 24), (0, 67), (1, 24), (1, 37)]
        .into_iter()
        .map(|(line, ch)| {
            let renamed = lsp.await_query_settled(
                std::time::Duration::from_secs(20),
                |lsp| lsp.rename(&lib, line, ch, "fresh"),
                |result| edit_sites(result).len() == want.len(),
            );
            edit_sites(&renamed)
        })
        .collect();
    let _ = std::fs::remove_dir_all(&root);
    for sites in from {
        assert_eq!(sites, want);
    }
}

/// A caller the editor never opened is read by the workspace scan.
#[test]
fn an_ensemble_call_in_an_unopened_file_c202() {
    let root = std::env::temp_dir().join(format!("tcl-lsp-e2e-2992-{}", std::process::id()));
    std::fs::create_dir_all(&root).expect("create workspace root");
    let owner = root.join("a.tcl");
    std::fs::write(&owner, TOOL).expect("write a.tcl");
    std::fs::write(root.join("b.tcl"), "puts [tool work]\n").expect("write b.tcl");
    let mut lsp = Lsp::at_workspace_root(&root);
    let uri = format!("file://{}", owner.to_string_lossy());
    lsp.open_ready(&uri, TOOL);
    let result = lsp.await_query_settled(
        std::time::Duration::from_secs(20),
        |lsp| lsp.references(&uri, 1, 9, true),
        |result| locations(result).len() == 2,
    );
    let found = locations(&result);
    let _ = std::fs::remove_dir_all(&root);
    assert!(found.iter().any(|l| l.uri.ends_with("b.tcl")), "{found:?}");
}

const DB: &str = "namespace eval db {\n    proc close {} { return ens }\n    namespace export close\n    namespace ensemble create\n}\n";

/// A word that calls a method of the object `db` is no call of the ensemble
/// `::db`. tclsh 8.6.18 to 9.1.0 print `objclose` for the first.
#[test]
fn an_object_named_like_the_ensemble_takes_the_call() {
    let class = "oo::class create Conn { method close {} { return objclose } }\n";
    let own = format!("{class}namespace eval app {{ Conn create db; puts [db close] }}\n");
    let global = format!("{class}Conn create db\nputs [db close]\n");
    let command = "sqlite3 db x\nputs [db close]\n".to_owned();
    let split = [
        format!("{class}Conn create db\n"),
        "puts [db close]\n".to_owned(),
    ];
    for others in [vec![own.clone()], vec![global], vec![command], split.into()] {
        let mut lsp = Lsp::tcl();
        let ensemble = unique_uri("tcl");
        lsp.open_ready(&ensemble, DB);
        let mut last = (String::new(), "");
        for source in &others {
            last = (unique_uri("tcl"), source);
            lsp.open_ready(&last.0, source);
        }
        let renamed = lsp.rename(&ensemble, 1, 9, "shut");
        assert_eq!(
            edit_sites(&renamed),
            [(ensemble.clone(), 1, 9), (ensemble.clone(), 2, 21)],
            "{others:?}"
        );
        let (uri, source) = last;
        let line = source.lines().count() - 1;
        let ch = source.lines().last().unwrap().rfind("close").unwrap();
        let definition = lsp.definition(
            &uri,
            u32::try_from(line).unwrap(),
            u32::try_from(ch).unwrap() + 1,
        );
        assert!(
            reference_sites(&definition)
                .iter()
                .all(|(found, ..)| *found != ensemble),
            "{others:?}: {definition:?}"
        );
    }

    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    lsp.open_ready(&uri, &format!("{DB}{own}"));
    let renamed = lsp.rename(&uri, 1, 9, "shut");
    assert_eq!(
        edit_sites(&renamed),
        [(uri.clone(), 1, 9), (uri.clone(), 2, 21)]
    );
}

/// An object in one namespace does not hide the ensemble from another.
#[test]
fn an_object_elsewhere_leaves_the_ensemble_its_calls() {
    let mut lsp = Lsp::tcl();
    let (a, b) = (unique_uri("tcl"), unique_uri("tcl"));
    lsp.open_ready(&a, DB);
    lsp.open_ready(
        &b,
        "oo::class create Conn { method close {} {} }\nnamespace eval app { Conn create db }\nputs [db close]\n",
    );
    let mut want = vec![(a.clone(), 1, 9), (a.clone(), 2, 21), (b, 2, 9)];
    want.sort();
    assert_eq!(edit_sites(&lsp.rename(&a, 1, 9, "shut")), want);
}

/// The first argument of a call names a new command only when nothing is
/// known of what it calls.
#[test]
fn an_ensemble_name_given_to_a_known_proc_is_no_handle() {
    let mut lsp = Lsp::tcl();
    let uris: Vec<String> = (0..3).map(|_| unique_uri("tcl")).collect();
    lsp.open_ready(&uris[0], DB);
    lsp.open_ready(&uris[1], "proc note {what} {}\n");
    lsp.open_ready(&uris[2], "note db\nputs [db close]\n");
    let mut want = vec![
        (uris[0].clone(), 1, 9),
        (uris[0].clone(), 2, 21),
        (uris[2].clone(), 1, 9),
    ];
    want.sort();
    assert_eq!(edit_sites(&lsp.rename(&uris[0], 1, 9, "shut")), want);
}

/// The edit covers the name inside the delimiters and nothing else.
#[test]
fn a_delimited_export_word_keeps_its_delimiters() {
    for word in ["{work}", "\"work\""] {
        let tool = format!(
            "namespace eval tool {{\n    proc work {{}} {{ return w }}\n    namespace export {word}\n    namespace ensemble create\n}}\n"
        );
        let mut lsp = Lsp::tcl();
        let (a, b) = (unique_uri("tcl"), unique_uri("tcl"));
        lsp.open_ready(&a, &tool);
        lsp.open_ready(&b, "puts [tool work]\n");
        for (uri, line, ch) in [(&a, 1, 9), (&b, 0, 12)] {
            let renamed = lsp.rename(uri, line, ch, "job");
            let export: Vec<_> = rename_edits(&renamed)
                .into_iter()
                .filter(|(found, _)| *found == a)
                .flat_map(|(_, edits)| edits)
                .map(|edit| edit["range"].clone())
                .filter(|range| range["start"]["line"] == 2)
                .collect();
            assert_eq!(
                export,
                [serde_json::json!({
                    "start": {"line": 2, "character": 22},
                    "end": {"line": 2, "character": 26},
                })],
                "{word}: {renamed}"
            );
        }
    }
}

/// Every `@` marks one spelling of the proc's name. A rename from any of them
/// rewrites them all and nothing else, and references list the same places.
fn assert_marked_sites(marked: &str) {
    let source = marked.replace('@', "");
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    lsp.open_ready(&uri, &source);
    let mut want = Vec::new();
    for (line, text) in (0u32..).zip(marked.lines()) {
        for (seen, (at, _)) in text.match_indices('@').enumerate() {
            want.push((line, u32::try_from(at - seen).unwrap()));
        }
    }
    let sites: Vec<_> = want
        .iter()
        .map(|&(line, ch)| (uri.clone(), u64::from(line), u64::from(ch)))
        .collect();
    for &(line, ch) in &want {
        let renamed = lsp.rename(&uri, line, ch, "fresh");
        assert_eq!(edit_sites(&renamed), sites, "from {line}:{ch} of\n{source}");
        let found = lsp.references(&uri, line, ch, true);
        for site in &sites {
            assert!(
                reference_sites(&found).contains(site),
                "{site:?} from {line}:{ch} of\n{source}"
            );
        }
    }
}

/// The subcommand of an ensemble can be an ensemble itself.
/// tclsh 8.5.19 to 9.1.0 run each program before and after the rename.
#[test]
fn a_call_through_nested_ensembles_is_renamed_3539() {
    for marked in [
        "namespace eval a {namespace eval b {proc @work {} {return w}; namespace export *; namespace ensemble create}; namespace export b; namespace ensemble create}\nputs [a b @work]\nputs [a::b @work]\n",
        "namespace eval a::b::c {proc @work {x} {return $x}; namespace export @work; namespace ensemble create}\nnamespace eval a::b {namespace export c; namespace ensemble create}\nnamespace eval a {namespace export b; namespace ensemble create}\nproc main {} {a b c @work 1}\nputs [main][a b c {@work} 2]\n",
        "namespace eval a {namespace eval b {proc @work {} {return w}; namespace ensemble create -subcommands {@work}}; namespace ensemble create -map {go ::a::b}}\nputs [a go @work]\n",
    ] {
        assert_marked_sites(marked);
    }
}

/// The words of a call end where its last word does, also after an empty one
/// that ends the file.
#[test]
fn a_nested_ensemble_call_may_end_in_an_empty_word_3539() {
    let tool = "namespace eval outer {namespace eval go {proc @work {x} {return $x}; namespace export *; namespace ensemble create}; namespace export *; namespace ensemble create}\n";
    for call in [
        "outer go @work {}",
        "outer go @work \"\"",
        "outer go @work []",
        "outer go @work {}\n",
        "outer go @work {a}",
        "puts [outer go @work {}]",
        "proc main {} {outer go @work {}}",
    ] {
        assert_marked_sites(&format!("{tool}{call}"));
    }
}

/// `-map` and `-subcommands` values can be built where they are given. A key
/// of a map is not the proc's name.
#[test]
fn an_ensemble_list_built_in_place_is_renamed_3539() {
    let tool = "namespace eval tool {proc @work {args} {return w}; namespace ensemble create";
    for marked in [
        format!(
            "{tool}}}\nnamespace ensemble configure tool -map [list work ::tool::@work]\nputs [tool work]\n"
        ),
        format!("{tool} -map [dict create work ::tool::@work]}}\nputs [tool work]\n"),
        format!(
            "{tool} -map [list go [list ::tool::@work 1] at {{::tool::@work 2}}]}}\nputs [tool go][tool at]\n"
        ),
        format!(
            "{tool} -map {{at ::tool::other}}}}\nproc tool::other {{}} {{}}\nnamespace ensemble configure tool -map [dict replace [namespace ensemble configure tool -map] go ::tool::@work]\nputs [tool go]\n"
        ),
        format!("{tool} -subcommands [list @work]}}\nputs [tool @work]\n"),
    ] {
        assert_marked_sites(&marked.replace("::tool::@work", "@::tool::work"));
    }
}

/// With `-parameters` the subcommand comes after them (tclsh 8.6.18 to 9.1.0).
#[test]
fn a_subcommand_after_ensemble_parameters_is_renamed_3539() {
    for marked in [
        "namespace eval tool {proc @work {p x} {return $p$x}; namespace export *; namespace ensemble create -parameters {p}}\nputs [tool 1 @work 2]\nputs [tool work @work work]\n",
        "namespace eval tool {proc @work {p q} {return $p$q}; namespace export *; namespace ensemble create -parameters [list p q]}\nset v 1\nputs [tool $v [clock seconds] @work]\n",
        "namespace eval a {namespace eval b {proc @work {p} {return $p}; namespace export *; namespace ensemble create -parameters p}; namespace export *; namespace ensemble create -parameters p}\nputs [a b b @work]\n",
    ] {
        assert_marked_sites(marked);
    }
}

/// Another file does not know where the subcommand is in these calls, so the
/// rename says so instead of missing them.
#[test]
fn a_call_that_cannot_be_followed_elsewhere_refuses_the_rename_3539() {
    for (tool, call, follows) in [
        (
            "namespace eval a {namespace eval b {proc work {} {return w}; namespace export *; namespace ensemble create}; namespace export b; namespace ensemble create}\n",
            "puts [a b work]\n",
            false,
        ),
        (
            "namespace eval a {namespace eval b {proc work {} {return w}; namespace export *; namespace ensemble create}; namespace export b; namespace ensemble create}\n",
            "puts [a::b work]\n",
            true,
        ),
        (
            "namespace eval a {proc zz {} {}; proc work {p} {return w}; namespace export *; namespace ensemble create -parameters p}\n",
            "set v 1\nputs [a $v work]\n",
            false,
        ),
    ] {
        let mut lsp = Lsp::tcl();
        let (lib, main) = (unique_uri("tcl"), unique_uri("tcl"));
        lsp.open_ready(&lib, tool);
        lsp.open_ready(&main, call);
        let ch = u32::try_from(tool.find("work").unwrap()).unwrap();
        if follows {
            let renamed = lsp.rename(&lib, 0, ch, "fresh");
            assert_eq!(edit_sites(&renamed).len(), 2, "{call}: {renamed}");
        } else {
            let refused = lsp.rename_error(&lib, 0, ch, "fresh").to_string();
            assert!(refused.contains("cannot be followed"), "{call}: {refused}");
        }
    }
}
