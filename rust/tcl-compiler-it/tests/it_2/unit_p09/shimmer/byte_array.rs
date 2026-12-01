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

#[allow(unused_imports)]
pub(crate) use tcl_compiler::shimmer::byte_array::*;

mod tests {
    #[allow(unused_imports)]
    use self::src_scope::*;
    #[allow(unused_imports)]
    mod src_scope {
        pub use std::collections::HashMap;
        pub use std::collections::HashSet;
        pub use tcl_compiler::cfg::{BlockId, Function as CfgFunction};
        pub use tcl_compiler::ir::Statement;
        pub use tcl_compiler::registry_invocation::NormalRepresentationInvocation;
        pub use tcl_compiler::sccp::cfg_order;
        pub use tcl_compiler::shimmer::ShimmerWarning;
        pub use tcl_compiler::shimmer::byte_array::*;
        pub use tcl_compiler::ssa::{SsaFunction, Symbol, ValueKey};
        pub use tcl_core_types::DiagCode;
        pub use tcl_lexer::Span;
        pub use tcl_registry::{ByteArrayEffect, BytePayloadSpec, TclType};
        pub use tcl_source::words::WordExpr;
        pub use tcl_source::words::WordPart;
    }
    use tcl_compiler::compilation_unit::CompilationUnit;
    use tcl_registry::CommandRegistry;

    fn irules_registry() -> std::sync::Arc<CommandRegistry> {
        tcl_registry::model::ingress::static_context_for("f5-irules")
            .commands()
            .clone()
    }

    /// Run the detector over `src`, returning the S110 warnings.
    fn warnings(src: &str, reg: &CommandRegistry) -> Vec<ShimmerWarning> {
        let cu = CompilationUnit::build_for(src, reg, false);
        tcl_compiler::shimmer::find_byte_array_warnings_for_cu(&cu, reg)
    }

    #[test]
    fn retained_byte_provenance_uses_literal_sigil_and_unicode_store_roots() {
        crate::install_surfaces();
        // naming.compiler.retained-representation-metadata
        // docs/design/analysis/name-resolution-proofs/retained-representation-metadata.md
        // Original SSA/representation projection; no C process/cache identity claim.
        let context =
            tcl_registry::model::ingress::resolve_environment("tcl9.0").default_context_registry();
        for (name, reference) in [("$value", "${$value}"), ("é(", "${é(}")] {
            let source = format!(
                "proc f {{}} {{set value PLAIN; set é PLAIN; set {{{name}}} [binary format c 200]; set damaged [string tolower {reference}]; encoding convertto utf-8 $damaged}}; f"
            );
            let unit = crate::unit_p09::shimmer::retained_representation_unit(
                &source,
                std::sync::Arc::clone(&context),
            );
            let function = unit.function("::f").expect("original procedure");
            assert!(
                tcl_compiler::shimmer::ShimmerContext::for_function(function, context.commands())
                    .is_some(),
                "actual source metadata"
            );
            let warnings =
                tcl_compiler::shimmer::find_byte_array_warnings_for_cu(&unit, context.commands());
            assert!(
                warnings
                    .iter()
                    .any(|warning| warning.code == DiagCode::S110),
                "literal {name}: {warnings:?}"
            );
            assert_ne!(
                function.ssa.var_symbol(name),
                function
                    .ssa
                    .var_symbol(if name == "$value" { "value" } else { "é" })
            );
        }
    }

    /// A `TCP::payload` getter coerced via `string map` and written back
    /// through `TCP::payload replace` corrupts the bytes (S110).
    #[test]
    fn tcp_payload_string_replace_roundtrip_fires() {
        crate::install_surfaces();
        let reg = irules_registry();
        let src = "when CLIENT_DATA {\n  set p [TCP::payload]\n  set q [string map {a b} $p]\n  \
                   TCP::payload replace 0 100 $q\n}";
        let w = warnings(src, &reg);
        assert!(
            w.iter().any(|w| w.code == DiagCode::S110),
            "expected S110 for payload round-trip, got: {w:?}"
        );
    }

    /// `binary scan` re-binarifies the damaged value in place — the documented
    /// fix — so the subsequent `replace` is silent.
    #[test]
    fn binary_scan_rebinarify_fix_silent() {
        crate::install_surfaces();
        let reg = irules_registry();
        let src = "when CLIENT_DATA {\n  set p [TCP::payload]\n  set q [string map {a b} $p]\n  \
                   binary scan $q a* q\n  TCP::payload replace 0 100 $q\n}";
        let w = warnings(src, &reg);
        assert!(
            w.iter().all(|w| w.code != DiagCode::S110),
            "binary scan fix must silence S110, got: {w:?}"
        );
    }

    /// `binary encode` also reads its data operand as bytes, installing the
    /// byte-array rep in place (registry `Rebinarifies { value_arg: 1 }`,
    /// tclsh 8.6-verified), so it clears the damage like `binary scan`.
    #[test]
    fn binary_encode_rebinarify_silent() {
        crate::install_surfaces();
        let reg = irules_registry();
        let src = "when CLIENT_DATA {\n  set p [TCP::payload]\n  set q [string map {a b} $p]\n  \
                   binary encode hex $q\n  TCP::payload replace 0 100 $q\n}";
        let w = warnings(src, &reg);
        assert!(
            w.iter().all(|w| w.code != DiagCode::S110),
            "binary encode re-binarifies its data operand, got: {w:?}"
        );
    }

    /// A wrap-character option is read as text, separately from the binary
    /// input. Encoding another value cannot repair that option's provenance.
    #[test]
    fn binary_encode_does_not_clear_non_value_args() {
        crate::install_surfaces();
        let reg = tcl_registry::model::ingress::static_context_for("tcl8.6").commands();
        let src = "proc f {} {set p [binary format c 200]; set q [string map {a b} $p]; binary encode base64 -maxlen 1 -wrapchar $q extra; encoding convertto utf-8 $q}";
        let w = warnings(src, reg);
        assert!(
            w.iter().any(|w| w.code == DiagCode::S110),
            "damage outside the value_arg slot must survive, got: {w:?}"
        );
    }

    #[test]
    fn standalone_encoder_reads_only_its_data_operand() {
        crate::install_surfaces();
        let registry = tcl_registry::model::ingress::static_context_for("tcl8.6").commands();
        let data = "proc f {} {set p [binary format c 200]; encoding convertto utf-8 $p}";
        assert!(
            warnings(data, registry)
                .iter()
                .any(|warning| warning.code == DiagCode::S110)
        );
        let name =
            "proc f {} {set codec [binary format a* utf-8]; encoding convertto $codec ordinary}";
        assert!(
            warnings(name, registry)
                .iter()
                .all(|warning| warning.code != DiagCode::S110)
        );
        let replaced = "rename encoding native_encoding; proc encoding args {return unchanged}; proc f {} {set p [binary format c 200]; encoding convertto utf-8 $p}";
        assert!(
            warnings(replaced, registry)
                .iter()
                .all(|warning| warning.code != DiagCode::S110)
        );
    }

    /// A clean writeback (getter → replace, no string coercion) is safe.
    #[test]
    fn clean_payload_writeback_silent() {
        crate::install_surfaces();
        let reg = irules_registry();
        let src = "when CLIENT_DATA {\n  set p [TCP::payload]\n  TCP::payload replace 0 100 $p\n}";
        let w = warnings(src, &reg);
        assert_eq!(w.len(), 0, "clean writeback must be silent, got: {w:?}");
    }

    /// Plain-Tcl `string toupper` on a `binary format` value fires immediately
    /// (case folding corrupts directly, no sink needed).
    #[test]
    fn plain_tcl_toupper_case_fold_fires() {
        crate::install_surfaces();
        let reg = CommandRegistry::build_default().project_for_profile(
            tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
        );
        let src = "proc f {} {\n  set b [binary format a* hello]\n  set u [string toupper $b]\n}";
        let w = warnings(src, &reg);
        assert!(
            w.iter().any(|w| w.code == DiagCode::S110),
            "expected S110 for case fold on binary, got: {w:?}"
        );
    }

    /// `mylib::bytes` is a command the registry declares nothing about, so
    /// the statement alone is no byte source; with the evidence an
    /// evaluation of it states — as `binary format`'s route does once it
    /// folds — `string toupper` on the value is the corruption S110 names.
    #[test]
    fn constructed_byte_array_evidence_is_a_byte_source() {
        crate::install_surfaces();
        use tcl_compiler::value_transfer::FoldedType;
        use tcl_registry::value_transfer::RepresentationEvidence;
        let reg = CommandRegistry::build_default();
        let src = "proc f {} {\n  set h [mylib::bytes]\n  set u [string toupper $h]\n}";
        let mut cu = CompilationUnit::build_for(src, &reg, false);
        let silent = tcl_compiler::shimmer::find_byte_array_warnings_for_cu(&cu, &reg);
        assert!(
            silent.is_empty(),
            "no byte source without evidence: {silent:?}"
        );
        let fu = cu
            .procedures
            .values_mut()
            .find(|fu| fu.name == "::f")
            .expect("the procedure");
        let h = fu.ssa.var_symbol("h").expect("the variable");
        fu.sccp.folded_types.insert(
            (h, 1),
            FoldedType {
                intrep: Some(TclType::ByteArray),
                shape: None,
                representation: RepresentationEvidence::Constructed(TclType::ByteArray),
            },
        );
        let found = tcl_compiler::shimmer::find_byte_array_warnings_for_cu(&cu, &reg);
        assert!(
            found.iter().any(|w| w.code == DiagCode::S110),
            "a constructed byte array is a byte source: {found:?}"
        );
    }

    /// `encoding convertto` on an already-binary value double-encodes (S110).
    #[test]
    fn encoding_convertto_double_encode_fires() {
        crate::install_surfaces();
        let reg = CommandRegistry::build_default().project_for_profile(
            tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
        );
        let src = "proc f {} {\n  set b [binary format a* hello]\n  set e [encoding convertto utf-8 $b]\n}";
        let w = warnings(src, &reg);
        assert!(
            w.iter().any(|w| w.code == DiagCode::S110),
            "expected S110 for convertto double-encode, got: {w:?}"
        );
        let replaced = format!("proc ::tcl::encoding::convertto {{args}} {{return safe}}\n{src}");
        assert!(
            warnings(&replaced, &reg)
                .iter()
                .all(|warning| warning.code != DiagCode::S110),
            "a replaced private conversion worker cannot donate the stock encoding effect"
        );
    }

    /// A plain string passed through `string toupper` is untracked — no S110.
    #[test]
    fn toupper_plain_string_silent() {
        crate::install_surfaces();
        let reg = CommandRegistry::build_default();
        let src = "proc f {} {\n  set s \"hello\"\n  set u [string toupper $s]\n}";
        let w = warnings(src, &reg);
        assert_eq!(w.len(), 0, "plain string toupper must be silent: {w:?}");
    }

    /// A document that merely names `*::payload` under a non-iRules dialect must
    /// not trip — the payload layout set is empty without the iRules pack.
    #[test]
    fn payload_names_outside_irules_dialect_silent() {
        crate::install_surfaces();
        let reg = CommandRegistry::build_default();
        let src = "proc f {} {\n  set p [TCP::payload]\n  set q [string map {a b} $p]\n  \
                   TCP::payload replace 0 100 $q\n}";
        let w = warnings(src, &reg);
        assert_eq!(
            w.len(),
            0,
            "payload names under plain Tcl must be silent: {w:?}"
        );
    }

    /// A pure-copy chain preserves provenance: the damage flows through `set r
    /// $q` to the sink.
    #[test]
    fn copy_chain_preserves_provenance_fires() {
        crate::install_surfaces();
        let reg = irules_registry();
        let src = "when CLIENT_DATA {\n  set p [TCP::payload]\n  set q [string map {a b} $p]\n  \
                   set r $q\n  TCP::payload replace 0 100 $r\n}";
        let w = warnings(src, &reg);
        assert!(
            w.iter().any(|w| w.code == DiagCode::S110),
            "expected S110 through copy chain, got: {w:?}"
        );
    }

    #[test]
    fn inert_word_text_never_creates_a_binary_source_or_read() {
        crate::install_surfaces();
        let reg = irules_registry();
        for value in ["{[TCP::payload]}", "{$binary}"] {
            let source = format!(
                "when CLIENT_DATA {{
set binary [TCP::payload]
set p {value}
\
                set q [string map {{a b}} $p]
TCP::payload replace 0 1 $q
}}"
            );
            assert!(
                !fires_s110(&source, &reg),
                "inert value {value}: {:?}",
                warnings(&source, &reg)
            );
        }
    }

    #[test]
    fn replacement_binary_command_does_not_inherit_a_source_contract() {
        crate::install_surfaces();
        let registry = CommandRegistry::build_default();
        let source = "rename binary saved_binary
proc binary {args} {return TEXT}
\
            set p [binary format c 200]
set q [string tolower $p]";
        assert!(
            !fires_s110(source, &registry),
            "{:?}",
            warnings(source, &registry)
        );
    }

    /// Empty source: no warnings, no panic.
    #[test]
    fn empty_source_silent() {
        crate::install_surfaces();
        let reg = irules_registry();
        let w = warnings("", &reg);
        assert_eq!(w, [] as [tcl_compiler::shimmer::ShimmerWarning; 0]);
    }

    fn fires_s110(src: &str, reg: &CommandRegistry) -> bool {
        warnings(src, reg).iter().any(|w| w.code == DiagCode::S110)
    }

    /// FP fix: `string range`/`index`/`reverse` keep the byte-array
    /// representation in both tclsh 8.6 and 9.0, so a `payload` getter passed
    /// through one of them and written back is byte-exact and must NOT fire
    /// S110 — the canonical `string range $payload …` → `payload replace`
    /// idiom.
    #[test]
    fn transparent_string_ops_on_payload_are_silent() {
        crate::install_surfaces();
        let reg = irules_registry();
        // Two-statement form.
        for op in [
            "string range $p 0 5",
            "string index $p 3",
            "string reverse $p",
        ] {
            let src = format!(
                "when CLIENT_DATA {{\n  set p [TCP::payload]\n  set q [{op}]\n  \
                 TCP::payload replace 0 100 $q\n}}"
            );
            assert!(
                !fires_s110(&src, &reg),
                "transparent op '{op}' must not fire S110 (two-statement), got: {:?}",
                warnings(&src, &reg),
            );
            // Inline sink form.
            let inline = format!(
                "when CLIENT_DATA {{\n  set p [TCP::payload]\n  \
                 TCP::payload replace 0 100 [{op}]\n}}"
            );
            assert!(
                !fires_s110(&inline, &reg),
                "transparent op '{op}' must not fire S110 (inline), got: {:?}",
                warnings(&inline, &reg),
            );
        }
    }

    /// TP control: the coercing `string` value builders still corrupt a byte
    /// array (they produce a character string), so they still fire.
    #[test]
    fn coercing_string_ops_on_payload_still_fire() {
        crate::install_surfaces();
        let reg = irules_registry();
        for op in [
            "string map {a b} $p",
            "string replace $p 0 0 Z",
            "string repeat $p 2",
        ] {
            let src = format!(
                "when CLIENT_DATA {{\n  set p [TCP::payload]\n  set q [{op}]\n  \
                 TCP::payload replace 0 100 $q\n}}"
            );
            assert!(
                fires_s110(&src, &reg),
                "coercing op '{op}' must fire S110, got: {:?}",
                warnings(&src, &reg),
            );
        }
    }

    #[test]
    fn string_insert_damage_uses_the_release_where_the_handler_exists() {
        crate::install_surfaces();
        let reg = tcl_registry::model::ingress::static_context_for("tcl9.0").commands();
        let source = "proc f {} {set p [binary format c 200]; set q [string insert $p 0 Z]; set e [encoding convertto utf-8 $q]}";
        assert!(fires_s110(source, reg), "{:?}", warnings(source, reg));
        let reg = irules_registry();
        let unavailable = "when CLIENT_DATA {set p [TCP::payload]; set q [string insert $p 0 Z]; TCP::payload replace 0 100 $q}";
        assert!(!fires_s110(unavailable, &reg));
    }

    /// Fire half: `string trim`/`trimleft`/`trimright` build a fresh
    /// character string whenever they actually trim, in both tclsh 8.6 and 9.0
    /// (`StringTrimCmd` → `Tcl_NewStringObj`; the compiled `INST_STR_TRIM`
    /// keeps the object only for a no-op trim). They are not
    /// byte-array-transparent, so a trimmed payload written back must fire.
    #[test]
    fn trim_ops_on_payload_fire() {
        crate::install_surfaces();
        let reg = irules_registry();
        for op in [
            "string trim $p",
            "string trimleft $p",
            "string trimright $p",
        ] {
            let src = format!(
                "when CLIENT_DATA {{\n  set p [TCP::payload]\n  set q [{op}]\n  \
                 TCP::payload replace 0 100 $q\n}}"
            );
            assert!(
                fires_s110(&src, &reg),
                "coercing op '{op}' must fire S110, got: {:?}",
                warnings(&src, &reg),
            );
        }
    }

    /// 9.0-source-corrected classification (silent half): trimming an
    /// untracked plain string is not byte-array corruption.
    #[test]
    fn trim_plain_string_silent() {
        crate::install_surfaces();
        let reg = irules_registry();
        let src = "when CLIENT_DATA {\n  set s \"hello \"\n  set q [string trim $s]\n  \
                   TCP::payload replace 0 100 $q\n}";
        assert!(
            !fires_s110(src, &reg),
            "trim on an untracked string must be silent, got: {:?}",
            warnings(src, &reg),
        );
    }

    /// A transparent op followed by a coercing op still fires: the transparent
    /// op propagates the binary provenance, then `string map` damages it.
    #[test]
    fn transparent_then_coerced_still_fires() {
        crate::install_surfaces();
        let reg = irules_registry();
        let src = "when CLIENT_DATA {\n  set p [TCP::payload]\n  set q [string range $p 0 5]\n  \
                   set r [string map {a b} $q]\n  TCP::payload replace 0 100 $r\n}";
        assert!(
            fires_s110(src, &reg),
            "range→map→replace must fire S110, got: {:?}",
            warnings(src, &reg),
        );
    }

    /// A transparent op preserves an *already-damaged* value's state: a value
    /// coerced by `string map` and then passed through `string range` is still
    /// damaged at the sink.
    #[test]
    fn transparent_preserves_prior_damage() {
        crate::install_surfaces();
        let reg = irules_registry();
        let src = "when CLIENT_DATA {\n  set p [TCP::payload]\n  set d [string map {a b} $p]\n  \
                   set q [string range $d 0 5]\n  TCP::payload replace 0 100 $q\n}";
        assert!(
            fires_s110(src, &reg),
            "map→range→replace must still fire S110 (damage survives a transparent op), got: {:?}",
            warnings(src, &reg),
        );
    }

    /// `append` damages its target variable (registry: command-level
    /// `Coerces` + `READS_BEFORE_WRITE` + `assigns_variable_at 0` — no
    /// hardcoded name).
    #[test]
    fn append_damages_target_fires() {
        crate::install_surfaces();
        let reg = irules_registry();
        let src = "when CLIENT_DATA {\n  set p [TCP::payload]\n  append p \" tail\"\n  \
                   TCP::payload replace 0 100 $p\n}";
        assert!(
            fires_s110(src, &reg),
            "append must damage its target, got: {:?}",
            warnings(src, &reg),
        );
    }

    /// Drift guard: the registry-resolved classification reproduces the
    /// source / re-binarify / label behaviour pinned here for the known
    /// commands.
    #[test]
    fn registry_resolution_matches_legacy_hardcoded_sets() {
        crate::install_surfaces();
        let reg = irules_registry();

        // Binary sources: `binary format` and `encoding convertto` (plus
        // payload getters below): case-folding their result is the S110
        // corruption.
        let plain = CommandRegistry::build_default().project_for_profile(
            tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
        );
        let folds = |producer: &str| {
            let src =
                format!("proc f {{}} {{\n  set v [{producer}]\n  set u [string toupper $v]\n}}");
            warnings(&src, &plain)
                .iter()
                .any(|warning| warning.code == DiagCode::S110)
        };
        for producer in ["binary format a* hello", "encoding convertto utf-8 hello"] {
            assert!(folds(producer), "{producer} must be a source");
        }
        // Non-sources stay non-sources.
        for producer in [
            "binary encode hex hello",
            "encoding convertfrom utf-8 hello",
            "string map {a b} hello",
            "format %s hello",
        ] {
            assert!(!folds(producer), "{producer} must not be a source");
        }

        // Re-binarifiers: `binary scan` (its value operand) and `binary
        // encode` (its data operand) clear earlier damage.
        for repair in ["binary scan $q a* q", "binary encode hex $q"] {
            let src = format!(
                "when CLIENT_DATA {{\n  set p [TCP::payload]\n  set q [string map {{a b}} $p]\n  {repair}\n  TCP::payload replace 0 100 $q\n}}"
            );
            assert!(
                warnings(&src, &reg)
                    .iter()
                    .all(|warning| warning.code != DiagCode::S110),
                "{repair} re-binarifies"
            );
        }

        // The known payload commands each have a byte-array payload layout.
        let layouts = reg.byte_array_payload_layouts();
        for proto in [
            "TCP::payload",
            "UDP::payload",
            "HTTP::payload",
            "SCTP::payload",
            "GTP::payload",
            "MQTT::payload",
            "DIAMETER::payload",
        ] {
            assert!(layouts.contains_key(proto), "{proto} layout missing");
        }
        // Sink data slots, per layout.
        assert_eq!(
            layouts["TCP::payload"].replace_data_arg(&["replace", "0", "100", "$q"]),
            Some(3),
        );
        assert_eq!(
            layouts["MQTT::payload"].replace_data_arg(&["replace", "$bad"]),
            Some(1),
        );
        assert_eq!(
            layouts["GTP::payload"]
                .replace_data_arg(&["replace", "-message", "$m", "0", "100", "$q"]),
            Some(5),
        );
    }
}
