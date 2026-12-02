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

//! The iRules sink families: IRULE3001 to IRULE3004 and IRULE3101.

// IRULE3001 (HTTP::respond body) — HTML_ESCAPED suppression, and the
// AssignValue-embedded `[HTTP::respond …]` path. f5-dialect, IR-gated.
mod irule3001_depth {
    use super::super::*;

    #[test]
    fn html_escaped_body_suppresses() {
        crate::install_surfaces();
        // f5-dialect: an HTML-escaping `string map` stamps HTML_ESCAPED →
        // IRULE3001 cleared.
        assert_eq!(
            of_code(
                "when HTTP_REQUEST {\nset raw [HTTP::query]\nset safe [string map {& &amp; < &lt; > &gt; {\"} &quot; \' &#39;} $raw]\nHTTP::respond 200 content $safe\n}",
                IR,
                "IRULE3001",
            ),
            [] as [tcl_compiler::taint::TaintWarning; 0]
        );
    }

    #[test]
    fn url_encoded_body_does_not_suppress() {
        crate::install_surfaces();
        // Dialect build: a standalone unit without an invocation dialect stays opaque.
        // URL_ENCODED is NOT an XSS mitigation for an HTML body — only
        // HTML_ESCAPED clears IRULE3001. URI::encode'd content still warns.
        let ws = dialect_of_code(
            "set raw [HTTP::query]\nset enc [URI::encode $raw]\nHTTP::respond 200 content $enc",
            IR,
            "IRULE3001",
        );
        assert_ne!(ws, [] as [tcl_compiler::taint::TaintWarning; 0]);
    }

    #[test]
    fn generic_tainted_body_warns_with_xss_message() {
        crate::install_surfaces();
        // Dialect build: a standalone unit without an invocation dialect stays opaque.
        // f5-dialect.
        let ws = dialect_of_code(
            "set raw [HTTP::payload]\nHTTP::respond 200 content $raw",
            IR,
            "IRULE3001",
        );
        assert_ne!(ws, [] as [tcl_compiler::taint::TaintWarning; 0]);
        assert!(
            ws[0].message.to_lowercase().contains("xss")
                || ws[0].message.to_lowercase().contains("content injection")
        );
    }
}

// IRULE3002 (HTTP::header / HTTP::cookie insert|replace value) — the CRLF_SAFE
// suppression family (CRLF_FREE / IP / PORT / FQDN), the `replace` subcommand,
// and that `remove`/`at` are not value sinks. f5-dialect, IR-gated.
mod irule3002_depth {
    use super::super::*;

    #[test]
    fn header_replace_tainted_value_warns() {
        crate::install_surfaces();
        // Dialect build: a standalone unit without an invocation dialect stays opaque.
        // f5-dialect: `replace` is a value sink just like `insert`.
        let ws = dialect_of_code(
            "set v [HTTP::header Host]\nHTTP::header replace X-Fwd $v",
            IR,
            "IRULE3002",
        );
        assert_ne!(ws, [] as [tcl_compiler::taint::TaintWarning; 0]);
        assert!(ws[0].sink_command.to_lowercase().contains("header"));
    }

    #[test]
    fn ip_value_clears_header_via_crlf_free() {
        crate::install_surfaces();
        // f5-dialect: an IP address is CRLF-free → IRULE3002 cleared in the
        // value position.
        assert_eq!(
            of_code(
                "when HTTP_REQUEST {\nset a [IP::client_addr]\nHTTP::header insert X-Real-IP $a\n}",
                IR,
                "IRULE3002",
            ),
            [] as [tcl_compiler::taint::TaintWarning; 0]
        );
    }

    #[test]
    fn port_value_clears_header() {
        crate::install_surfaces();
        // f5-dialect.
        assert_eq!(
            of_code(
                "when HTTP_REQUEST {\nset p [TCP::client_port]\nHTTP::header insert X-Port $p\n}",
                IR,
                "IRULE3002",
            ),
            [] as [tcl_compiler::taint::TaintWarning; 0]
        );
    }

    #[test]
    fn fqdn_value_clears_header() {
        crate::install_surfaces();
        // f5-dialect.
        assert_eq!(
            of_code(
                "when HTTP_REQUEST {\nset s [SSL::sni]\nHTTP::header insert X-SNI $s\n}",
                IR,
                "IRULE3002",
            ),
            [] as [tcl_compiler::taint::TaintWarning; 0]
        );
    }

    #[test]
    fn html_and_crlf_map_clears_header_via_crlf_free_component() {
        crate::install_surfaces();
        // A mapping that deletes CR and LF and escapes & < > " ' earns both
        // colours (`MappingSanitises`). The CRLF_FREE component IS in CRLF_SAFE
        // → the value clears IRULE3002 in the header value position.
        assert_eq!(
            of_code(
                "when HTTP_REQUEST {\nset raw [HTTP::header Host]\nset e [string map {\\r {} \\n {} & &amp; < &lt; > &gt; {\"} &quot; \' &#39;} $raw]\nHTTP::header insert X-H $e\n}",
                IR,
                "IRULE3002",
            ),
            [] as [tcl_compiler::taint::TaintWarning; 0]
        );
    }

    #[test]
    fn html_only_map_does_not_clear_header() {
        crate::install_surfaces();
        // HTML_ESCAPED alone leaves CR and LF, so IRULE3002 still fires.
        let ws = dialect_of_code(
            "when HTTP_REQUEST {\nset raw [HTTP::header Host]\nset e [string map {& &amp; < &lt; > &gt; {\"} &quot; \' &#39;} $raw]\nHTTP::header insert X-H $e\n}",
            IR,
            "IRULE3002",
        );
        assert_ne!(ws, [] as [tcl_compiler::taint::TaintWarning; 0]);
    }

    #[test]
    fn bare_html_escaped_colour_is_not_crlf_safe() {
        crate::install_surfaces();
        // Lattice-level: the HTML_ESCAPED colour on its own does NOT prove CRLF
        // safety (it rewrites `<`/`>`/`&` but can still carry raw CR/LF), so it is
        // excluded from CRLF_SAFE — the reason the suppression above rides on the
        // command's CRLF_FREE component, not on HTML_ESCAPED.
        assert!(!TaintColour::CRLF_SAFE.contains(TaintColour::HTML_ESCAPED));
        assert!(!TaintColour::CRLF_SAFE.contains(TaintColour::URL_ENCODED));
    }

    #[test]
    fn cookie_replace_tainted_value_warns() {
        crate::install_surfaces();
        // Dialect build: a standalone unit without an invocation dialect stays opaque.
        // f5-dialect.
        let ws = dialect_of_code(
            "set v [HTTP::cookie value sid]\nHTTP::cookie replace sid value $v",
            IR,
            "IRULE3002",
        );
        assert_ne!(ws, [] as [tcl_compiler::taint::TaintWarning; 0]);
    }

    #[test]
    fn header_at_subcommand_not_a_sink() {
        crate::install_surfaces();
        // `HTTP::header at` is a getter-ish subcommand, not insert/replace → no
        // IRULE3002 even with a tainted argument.
        assert_eq!(
            of_code(
                "set v [HTTP::header Host]\nHTTP::header at $v",
                IR,
                "IRULE3002",
            ),
            [] as [tcl_compiler::taint::TaintWarning; 0]
        );
    }
}

// IRULE3003 (log) — the CRLF_SAFE suppression family and the URI::encode and
// CR/LF-deleting `string map` CRLF_FREE augmentation, exercised through `log` value positions beyond
// taint.rs's IP/PORT/SNI/URI/HTML set. f5-dialect, IR-gated.
mod irule3003_depth {
    use super::super::*;

    #[test]
    fn http_uri_path_colour_does_not_clear_log() {
        crate::install_surfaces();
        // Dialect build: a standalone unit without an invocation dialect stays opaque.
        // PATH_PREFIXED is a T102 mitigation, NOT a CRLF mitigation: an HTTP::uri
        // (which carries PATH_PREFIXED, not CRLF_FREE) still trips IRULE3003.
        let ws = dialect_of_code("set u [HTTP::uri]\nlog local0. $u", IR, "IRULE3003");
        assert_ne!(ws, [] as [tcl_compiler::taint::TaintWarning; 0]);
    }

    #[test]
    fn uri_encode_clears_log_via_crlf_free() {
        crate::install_surfaces();
        // f5-dialect: URI::encode augments CRLF_FREE → IRULE3003 cleared.
        assert_eq!(
            of_code(
                "when HTTP_REQUEST {\nset raw [HTTP::query]\nset e [URI::encode $raw]\nlog local0. $e\n}",
                IR,
                "IRULE3003",
            ),
            [] as [tcl_compiler::taint::TaintWarning; 0]
        );
    }

    #[test]
    fn html_and_crlf_map_clears_log_via_crlf_free() {
        crate::install_surfaces();
        // f5-dialect: the combined mapping earns CRLF_FREE as well.
        assert_eq!(
            of_code(
                "when HTTP_REQUEST {\nset raw [HTTP::query]\nset e [string map {\\r {} \\n {} & &amp; < &lt; > &gt; {\"} &quot; \' &#39;} $raw]\nlog local0. $e\n}",
                IR,
                "IRULE3003",
            ),
            [] as [tcl_compiler::taint::TaintWarning; 0]
        );
    }

    #[test]
    fn log_message_mentions_log_injection() {
        crate::install_surfaces();
        // Dialect build: a standalone unit without an invocation dialect stays opaque.
        // f5-dialect.
        let ws = dialect_of_code(
            "set x [HTTP::header User-Agent]\nlog local0. $x",
            IR,
            "IRULE3003",
        );
        assert_ne!(ws, [] as [tcl_compiler::taint::TaintWarning; 0]);
        assert!(
            ws[0].message.to_lowercase().contains("log injection")
                || ws[0].message.to_lowercase().contains("log forging")
        );
    }
}

// IRULE3004 (HTTP::redirect open-redirect) — the REDIRECT_SAFE family
// (PATH_PREFIXED via HTTP::uri, PATH_NORMALISED via file normalize) vs a generic
// tainted target. taint.rs has an irule3004 module; this adds the
// file-normalize same-origin proof and the not-in-tcl86 gate.
// f5-dialect, IR-gated.
mod irule3004_depth {
    use super::super::*;

    #[test]
    fn path_prefixed_target_suppresses() {
        crate::install_surfaces();
        // f5-dialect: HTTP::uri starts with `/` (PATH_PREFIXED ⊂ REDIRECT_SAFE)
        // → same-origin, no open redirect.
        assert_eq!(
            of_code(
                "when HTTP_REQUEST {\nset u [HTTP::uri]\nHTTP::redirect $u\n}",
                IR,
                "IRULE3004"
            ),
            [] as [tcl_compiler::taint::TaintWarning; 0]
        );
    }

    #[test]
    fn normalised_path_target_suppresses() {
        crate::install_surfaces();
        // A normalised path routes back to the current host. TMM has no
        // `file`; its normaliser is the getter's `-normalized` flag.
        assert_eq!(
            of_code(
                "when HTTP_REQUEST {\nset t [HTTP::path -normalized]\nHTTP::redirect $t\n}",
                IR,
                "IRULE3004",
            ),
            [] as [tcl_compiler::taint::TaintWarning; 0]
        );
    }

    #[test]
    fn generic_header_target_warns_with_open_redirect_message() {
        crate::install_surfaces();
        // Dialect build: a standalone unit without an invocation dialect stays opaque.
        // f5-dialect: a raw header value (no path colour) → open redirect.
        let ws = dialect_of_code(
            "set loc [HTTP::header Location]\nHTTP::redirect $loc",
            IR,
            "IRULE3004",
        );
        assert_ne!(ws, [] as [tcl_compiler::taint::TaintWarning; 0]);
        assert!(
            ws[0].message.to_lowercase().contains("open redirect")
                || ws[0].message.to_lowercase().contains("redirect")
        );
    }

    #[test]
    fn redirect_not_classified_under_plain_tcl() {
        crate::install_surfaces();
        // Under tcl8.6 the HTTP::redirect sink is not classified → no IRULE3004
        // even though `read` taints `$loc`.
        assert_eq!(
            of_code("set loc [read $fd]\nHTTP::redirect $loc", D, "IRULE3004",),
            [] as [tcl_compiler::taint::TaintWarning; 0]
        );
    }
}

// IRULE3101 setter-constraint — the three argument shapes (literal / pure
// var-ref / dynamic) and the PATH_NORMALISED/PATH_BOUNDED suppressors beyond
// taint.rs's literal+PATH_PREFIXED cases. f5-dialect, IR-gated.
mod irule3101_depth {
    use super::super::*;

    #[test]
    fn dynamic_interpolation_target_always_warns() {
        crate::install_surfaces();
        // A `${x}`-interpolated value cannot be proven `/`-prefixed at analysis
        // time → IRULE3101 (the "dynamic" case, distinct from a pure var-ref).
        let ws = of_code(
            "set x [HTTP::payload]\nHTTP::uri \"${x}/p\"",
            IR,
            "IRULE3101",
        );
        assert_eq!(ws.len(), 1);
        assert!(ws[0].sink_command.contains("HTTP::uri"));
    }

    #[test]
    fn command_sub_target_always_warns() {
        crate::install_surfaces();
        // `[…]` command-sub target — also the dynamic case → warn.
        let ws = of_code("HTTP::uri [HTTP::header X-Path]", IR, "IRULE3101");
        assert_eq!(ws.len(), 1);
    }

    #[test]
    fn normalised_path_var_suppresses() {
        crate::install_surfaces();
        // A normalised path is a safe setter operand. TMM has no `file` or
        // `read`; its normaliser is the getter's `-normalized` flag.
        assert_eq!(
            of_code(
                "when HTTP_REQUEST {\nset p [HTTP::path -normalized]\nHTTP::path $p\n}",
                IR,
                "IRULE3101",
            ),
            [] as [tcl_compiler::taint::TaintWarning; 0]
        );
    }

    #[test]
    fn http_path_dynamic_target_warns() {
        crate::install_surfaces();
        let ws = of_code(
            "set seg [HTTP::payload]\nHTTP::path \"api/${seg}\"",
            IR,
            "IRULE3101",
        );
        assert_eq!(ws.len(), 1);
    }

    #[test]
    fn literal_with_slash_clean_both_setters() {
        crate::install_surfaces();
        assert_eq!(
            of_code("HTTP::uri /a/b", IR, "IRULE3101"),
            [] as [tcl_compiler::taint::TaintWarning; 0]
        );
        assert_eq!(
            of_code("HTTP::path /a/b", IR, "IRULE3101"),
            [] as [tcl_compiler::taint::TaintWarning; 0]
        );
    }

    #[test]
    fn not_classified_under_plain_tcl() {
        crate::install_surfaces();
        // The setter constraint is dialect-gated: a literal non-slash target
        // under tcl8.6 emits nothing (defence-in-depth gate).
        assert_eq!(
            of_code("HTTP::uri relativepath", D, "IRULE3101"),
            [] as [tcl_compiler::taint::TaintWarning; 0]
        );
    }
}
