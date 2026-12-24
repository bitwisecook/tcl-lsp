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
