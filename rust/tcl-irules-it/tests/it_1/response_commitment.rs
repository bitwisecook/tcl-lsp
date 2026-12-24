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

use tcl_irules::response_commitment::*;

fn handlers(source: &str) -> Vec<ResponseHandler> {
    crate::support::install_surfaces();
    let registry = tcl_registry::model::ingress::static_context_for("f5-irules").commands();
    response_handlers(source, registry).expect("resolved handlers")
}

const COMMIT: &str = r#"when HTTP_REQUEST priority 100 {
    log local0. [list before [HTTP::has_responded]]
    HTTP::respond 200 content "lab probe"
    log local0. [list after [HTTP::has_responded]]
    return
}"#;
const READ: &str = "when HTTP_REQUEST priority 900 { set value [HTTP::header X-Probe] }";

#[test]
fn return_exports_commitment_and_header_has_an_exact_range() {
    let a = handlers(COMMIT);
    let b = handlers(READ);
    let findings = find_response_reads(&[&b, &a]);
    let [finding] = findings.as_slice() else {
        panic!("expected one matching header read: {findings:?}");
    };
    assert!(finding.certain);
    assert_eq!((finding.origin, finding.consumer), (1, 0));
    assert_eq!(
        &READ[finding.read.start() as usize..finding.read.end() as usize],
        "HTTP::header"
    );
    assert_eq!(
        &COMMIT[finding.response.start() as usize..finding.response.end() as usize],
        "HTTP::respond"
    );
    assert!(
        find_response_reads(&[&b]).is_empty(),
        "next request starts clear"
    );
}

#[test]
fn equal_priority_uses_attachment_order_and_unsafe_read_ends_the_path() {
    let a = handlers(&COMMIT.replace("priority 100", "priority 500"));
    let b = handlers(&READ.replace("priority 900", "priority 500"));
    let later = handlers(READ);
    let findings = find_response_reads(&[&a, &b, &later]);
    assert_eq!(findings.len(), 1);
    assert_eq!(findings[0].consumer, 1);
    assert!(find_response_reads(&[&b, &a]).is_empty());
}

#[test]
fn path_comparison_checks_the_read_before_branching() {
    let a = handlers(
        r#"when HTTP_REQUEST priority 100 {
    if {[HTTP::path] ne "/marked"} { return }
    HTTP::respond 200 content ok
}"#,
    );
    let read = handlers(READ);
    let conditional = find_response_reads(&[&a, &read]);
    assert_eq!(conditional.len(), 1);
    assert!(!conditional[0].certain);
    let unrelated = handlers(
        r#"when HTTP_REQUEST priority 900 {
    if {[HTTP::path] eq "/ordinary"} { HTTP::header X-Probe }
}"#,
    );
    let findings = find_response_reads(&[&a, &unrelated]);
    assert_eq!(findings.len(), 1);
    assert!(!findings[0].certain);
    let guard = handlers(
        r"when HTTP_REQUEST priority 900 {
    if {[HTTP::has_responded]} { return }
    HTTP::header X-Probe
}",
    );
    assert!(find_response_reads(&[&a, &guard]).is_empty());
    let marked_source = r#"when HTTP_REQUEST priority 900 {
    if {[HTTP::path] eq "/marked"} { HTTP::header X-Probe }
}"#;
    let marked = handlers(marked_source);
    let [finding] = find_response_reads(&[&a, &marked])
        .try_into()
        .expect("the path getter fails before reaching the header");
    assert!(!finding.certain);
    assert_eq!(
        &marked_source[finding.read.start() as usize..finding.read.end() as usize],
        "HTTP::path"
    );
}

#[test]
fn caught_redirect_commits_and_caught_getters_preserve_that_state() {
    let redirect = handlers(
        "when HTTP_REQUEST priority 100 { set rc [catch {HTTP::redirect http://lab.example.test/redir} r]; return }",
    );
    let prefix = "when HTTP_REQUEST priority 900 { catch {HTTP::header value X-Probe} value;";
    for (call, name) in [
        ("HTTP::header value X-Probe", "HTTP::header"),
        ("HTTP::path", "HTTP::path"),
        ("HTTP::uri", "HTTP::uri"),
    ] {
        let source = format!("{prefix} set value [{call}] }}");
        let reader = handlers(&source);
        let [finding] = find_response_reads(&[&redirect, &reader])
            .try_into()
            .unwrap_or_else(|items| panic!("{call}: {items:?}"));
        assert!(finding.certain);
        assert_eq!(
            &source[finding.read.start() as usize..finding.read.end() as usize],
            name
        );
    }
}

#[test]
fn opaque_lifetimes_wrong_argument_order_and_other_events_do_not_spill() {
    let b = handlers(READ);
    for source in [
        "when HTTP_REQUEST priority 100 { HTTP::respond -version 1.1 200 content body }",
        "when HTTP_REQUEST priority 100 { HTTP::respond 200 content body; HTTP::retry }",
        "when HTTP_REQUEST priority 100 { HTTP::respond 200 content body; event disable all }",
        "when HTTP_RESPONSE priority 100 { HTTP::respond 200 content body }",
    ] {
        assert!(
            find_response_reads(&[&handlers(source), &b]).is_empty(),
            "{source}"
        );
    }
}
