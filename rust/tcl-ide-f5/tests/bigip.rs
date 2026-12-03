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

use tcl_ide_f5::bigip::{
    bigip_code_actions, document_symbols, is_bigip_conf_name, is_bigip_conf_uri,
};
use tcl_ide_model::positions::LspRange;
use tcl_ide_symbols::document_symbols::DocumentSymbol;
use tcl_lsp_core::code_actions::CodeAction;

const SAMPLE: &str = "\
auth password-policy {
    lockout-duration 10
}
net self-allow {
    defaults {
        tcp:443
    }
}
sys diags ihealth {
    user admin
}
ltm pool /Common/p1 {
    members {
        1.2.3.4:80 { }
    }
}
ltm rule /Common/r {
    when HTTP_REQUEST {
        log local0. \"$M$mn$9uYx+bTjLD8YSGZA=\"
    }
}
";

#[test]
fn a_protocol_uri_is_classified_by_its_decoded_last_segment() {
    assert!(is_bigip_conf_uri("file:///x/bigip.conf"));
    assert!(is_bigip_conf_uri("file:///etc/BIGIP_BASE.CONF"));
    assert!(is_bigip_conf_uri("file:///x/bigip%2Econf"));
    assert!(is_bigip_conf_uri("file:///my%20dir/bigip_gtm.conf"));
    assert!(is_bigip_conf_uri("vscode-vfs://github/org/repo/bigip.conf"));
    assert!(is_bigip_conf_uri("untitled:bigip.conf"));
    // A literal backslash is part of a POSIX name, not a separator.
    assert!(!is_bigip_conf_uri("file:///tmp/a%5Cbigip.conf"));
    assert!(!is_bigip_conf_uri("file:///x/notbigip.conf"));
    assert!(!is_bigip_conf_uri("file:///x/bigip.conf/"));
    assert!(!is_bigip_conf_uri("file:///x/bigip%FF.conf"));
    assert!(!is_bigip_conf_uri("not a uri"));
}

#[test]
fn recognises_canonical_basenames() {
    assert!(is_bigip_conf_name("file:///x/bigip.conf"));
    assert!(is_bigip_conf_name("file:///etc/BIGIP_BASE.CONF"));
    assert!(is_bigip_conf_name("bigip_gtm.conf"));
    assert!(!is_bigip_conf_name("file:///x/app.tcl"));
    assert!(!is_bigip_conf_name("file:///x/notbigip.conf"));
}

fn flatten(syms: &[DocumentSymbol], out: &mut Vec<String>) {
    for s in syms {
        out.push(s.name.clone());
        flatten(&s.children, out);
    }
}

#[test]
fn outline_has_only_non_empty_names() {
    let syms = document_symbols(SAMPLE);
    assert!(!syms.is_empty(), "expected a non-empty BIG-IP outline");
    let mut names = Vec::new();
    flatten(&syms, &mut names);
    assert!(
        names.iter().all(|n| !n.is_empty()),
        "empty symbol name in outline: {names:?}"
    );
}

#[test]
fn nameless_singleton_falls_back_to_kind_label() {
    let syms = document_symbols(SAMPLE);
    let mut names = Vec::new();
    flatten(&syms, &mut names);
    // The module folder is named after the module word.
    assert!(names.contains(&"auth".to_owned()), "{names:?}");
    // The nameless `auth password-policy` singleton surfaces by its
    // kind label rather than an empty string.
    assert!(names.contains(&"password-policy".to_owned()), "{names:?}");
}

#[test]
fn named_objects_keep_their_full_path() {
    let syms = document_symbols(SAMPLE);
    let mut names = Vec::new();
    flatten(&syms, &mut names);
    assert!(names.contains(&"/Common/p1".to_owned()), "{names:?}");
    assert!(names.contains(&"/Common/r".to_owned()), "{names:?}");
}

#[test]
fn quoted_header_braces_keep_both_stanzas_and_their_source_ranges() {
    let source = "  ltm pool \"/Common/𐐀{b\" { }\nltm pool /Common/second {\n  # ignored }\n}\nltm pool /Common/wip {é";
    let symbols = document_symbols(source);
    let leaves = &symbols[0].children[0].children;
    assert_eq!(leaves.len(), 3);
    assert_eq!(leaves[0].name, "/Common/𐐀{b");
    assert_eq!(leaves[0].range.start_character, 2);
    assert_eq!(
        leaves[0].range.end_character,
        u32::try_from(source.lines().next().unwrap().encode_utf16().count()).unwrap()
    );
    assert_eq!(leaves[1].name, "/Common/second");
    assert_eq!(
        (leaves[1].range.start_line, leaves[1].range.end_line),
        (1, 3)
    );
    assert_eq!(leaves[2].name, "/Common/wip");
    let range = |line| LspRange {
        start_line: line,
        end_line: line,
        start_character: 0,
        end_character: 0,
    };
    assert!(
        bigip_code_actions(source, range(1), "file:///bigip.conf", None)
            .iter()
            .any(|a| a.title.contains("/Common/second"))
    );
    assert_eq!(
        bigip_code_actions(source, range(4), "file:///bigip.conf", None),
        [] as [CodeAction; 0]
    );
}

#[test]
fn empty_source_yields_no_symbols() {
    assert_eq!(
        document_symbols(""),
        [] as [tcl_ide_symbols::document_symbols::DocumentSymbol; 0]
    );
}
