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
pub(crate) use tcl_compiler::shimmer::hints::*;

mod tests {
    #[allow(unused_imports)]
    use self::src_scope::*;
    #[allow(unused_imports)]
    mod src_scope {
        pub use std::borrow::Cow;
        pub use tcl_compiler::analyses::{ConstValue, LatticeValue};
        pub use tcl_compiler::shimmer::hints::*;
        pub use tcl_registry::value_transfer::{NumericValue, RepresentationEvidence};
        pub use tcl_registry::{CommandRegistry, TclType};
        pub use tcl_syntax::boolean::parse_boolean_word;
        pub use tcl_syntax::number::{self, NumberSyntax, ParseFlags};
    }
    use tcl_registry::CommandRegistry;

    fn registry() -> CommandRegistry {
        CommandRegistry::build_default()
    }

    /// `llength` of a numeric value costs a list conversion on Tcl 8.6, but
    /// the 9.x native length route keeps the captured numeric cache, so no
    /// shimmer is reported there.
    #[test]
    fn length_cost_requires_a_captured_class_and_the_selected_operand() {
        crate::install_surfaces();
        for name in ["tcl8.6", "tcl9.0", "tcl9.1"] {
            let profile = tcl_dialect::DialectProfile::find(name).unwrap();
            let registry =
                tcl_registry::model::ingress::static_context_for_profile(profile).commands();
            let unit = tcl_compiler::compilation_unit::CompilationUnit::build_for_profile(
                "set x 0; incr x; llength $x",
                registry,
                false,
                profile,
            );
            let warnings = tcl_compiler::shimmer::find_shimmer_warnings_for_cu(&unit, registry);
            assert_eq!(
                warnings
                    .iter()
                    .any(|warning| warning.variable == "x" && warning.command == "llength"),
                name == "tcl8.6",
                "{name}: {warnings:?}"
            );
        }
    }

    #[test]
    fn arg_shimmer_type_incr_varname() {
        crate::install_surfaces();
        // `incr varName` — arg 0 expects Int with shimmers=true.
        let r = registry();
        assert_eq!(
            arg_shimmer_type(&r, "incr", &["myvar"], 0),
            Some(TclType::Int)
        );
    }

    #[test]
    fn arg_shimmer_type_lindex_list() {
        crate::install_surfaces();
        // `lindex list ?index...?` — arg 0 expects List with shimmers=true.
        let r = registry();
        assert_eq!(
            arg_shimmer_type(&r, "lindex", &["$mylist", "0"], 0),
            Some(TclType::List)
        );
    }

    #[test]
    fn arg_shimmer_type_subcommand_string_index_charindex() {
        crate::install_surfaces();
        // `string index string charIndex` — sub arg 1 (overall arg 2) expects Int.
        // args: ["index", "$s", "3"] → arg_index=2 → sub_idx=1 → Int
        let r = registry();
        assert_eq!(
            arg_shimmer_type(&r, "string", &["index", "$s", "3"], 2),
            Some(TclType::Int)
        );
    }

    #[test]
    fn arg_shimmer_type_subcommand_arg0_is_subcommand_word() {
        crate::install_surfaces();
        // arg_index=0 is the subcommand word itself — should return None (sub_idx underflow).
        let r = registry();
        assert_eq!(
            arg_shimmer_type(&r, "string", &["index", "$s", "3"], 0),
            None
        );
    }

    #[test]
    fn arg_shimmer_type_unknown_command_is_none() {
        crate::install_surfaces();
        let r = registry();
        assert_eq!(arg_shimmer_type(&r, "_nonexistent_", &[], 0), None);
    }

    #[test]
    fn arg_shimmer_type_binary_decode_data_is_arg1_not_format_keyword() {
        crate::install_surfaces();
        // `binary decode format data` — sub arg 1 (overall arg 2) is `data`,
        // read via its string rep only: dual-ported, the intrep is KEPT
        // (tclsh-verified: `set d 4142; binary decode hex $d` leaves `d` an
        // int), so it is not a shimmer position. Sub arg 0 (the
        // `format` keyword, e.g. "hex") never carried the hint.
        let r = registry();
        assert_eq!(
            arg_shimmer_type(&r, "binary", &["decode", "hex", "$data"], 2),
            None,
            "reading the string rep is not a shimmer (dual-porting)"
        );
        assert_eq!(
            arg_shimmer_type(&r, "binary", &["decode", "hex", "$data"], 1),
            None,
            "the 'format' keyword slot must not carry the shimmer hint"
        );
        // `binary encode` genuinely installs the byte-array intrep on `data`.
        assert_eq!(
            arg_shimmer_type(&r, "binary", &["encode", "hex", "$data"], 2),
            Some(TclType::ByteArray)
        );
    }

    #[test]
    fn arg_shimmer_expectation_string_length_transparent_bytearray() {
        crate::install_surfaces();
        // `string length` installs the string intrep on its subject
        // (tclsh-verified: an int becomes `string`) — but a pure byte array
        // short-circuits to its byte count and keeps its rep, which the
        // registry expresses via `transparent_from`.
        let r = registry();
        let exp = arg_shimmer_expectation(&r, "string", &["length", "$s"], 1)
            .expect("string length subject must be a shimmer position");
        assert_eq!(exp.expected, TclType::String);
        assert!(exp.is_transparent_from(TclType::ByteArray));
        assert!(!exp.is_transparent_from(TclType::List));
    }

    #[test]
    fn arg_shimmer_type_binary_encode_data_is_arg1_expects_bytearray() {
        crate::install_surfaces();
        // `binary encode format data` — `data` is the raw bytes being
        // encoded, so it expects ByteArray (the reverse of `decode`).
        let r = registry();
        assert_eq!(
            arg_shimmer_type(&r, "binary", &["encode", "hex", "$data"], 2),
            Some(TclType::ByteArray)
        );
    }

    #[test]
    fn arg_shimmer_type_dict_getd_family_matches_dict_get() {
        crate::install_surfaces();
        // `dict getd`/`getdef`/`getwithdefault` (Tcl 9.0 TIP 342 synonyms of
        // `dict get` with a default) must carry the same Dict shimmer hint
        // as plain `dict get`.
        let r = registry();
        for sub in ["getd", "getdef", "getwithdefault", "get"] {
            assert_eq!(
                arg_shimmer_type(&r, "dict", &[sub, "$d", "k", "default"], 1),
                Some(TclType::Dict),
                "dict {sub} should shimmer its dict argument like dict get",
            );
        }
    }

    /// `string first`/`last` install the string intrep on BOTH the needle
    /// and the haystack (tclsh8.6-verified: `set l [list 1 2 3]; string
    /// first x $l` flips `l`'s representation list→string, and so does the
    /// needle position). The startIndex position keeps its Int hint.
    #[test]
    fn arg_shimmer_expectation_string_first_last_needle_and_haystack() {
        crate::install_surfaces();
        let r = registry();
        for sub in ["first", "last"] {
            for (arg_index, label) in [(1usize, "needle"), (2usize, "haystack")] {
                let exp = arg_shimmer_expectation(&r, "string", &[sub, "$n", "$h", "1"], arg_index)
                    .unwrap_or_else(|| panic!("string {sub} {label} must be a shimmer position"));
                assert_eq!(exp.expected, TclType::String, "string {sub} {label}");
                // 9.0's TclStringFirst/Last keep the rep only for the
                // both-pure-byte-array pair; the positional hint cannot see
                // the sibling operand, so ByteArray is transparent (the
                // 9.0-safe under-approximation — 8.6 actually converts).
                assert!(exp.is_transparent_from(TclType::ByteArray));
                assert!(!exp.is_transparent_from(TclType::List));
            }
            assert_eq!(
                arg_shimmer_type(&r, "string", &[sub, "$n", "$h", "$i"], 3),
                Some(TclType::Int),
                "string {sub} startIndex keeps its Int hint"
            );
        }
    }

    /// `string map`'s mapping takes the dict path only for a pure dict and
    /// otherwise goes through `TclListObjGetElements` — tclsh8.6-verified:
    /// a plain-string mapping flips to `list`, a list mapping stays `list`,
    /// a `dict create` mapping stays `dict`. The former `expected: Dict`
    /// hint was refuted by that probe.
    #[test]
    fn arg_shimmer_expectation_string_map_mapping_is_list_dict_transparent() {
        crate::install_surfaces();
        let r = registry();
        let exp = arg_shimmer_expectation(&r, "string", &["map", "$m", "$s"], 1)
            .expect("string map mapping must be a shimmer position");
        assert_eq!(exp.expected, TclType::List);
        assert!(exp.is_transparent_from(TclType::Dict));
        assert!(!exp.is_transparent_from(TclType::ByteArray));
    }

    /// `string map`'s subject is read via `Tcl_GetUnicodeFromObj` in both
    /// 8.6 and 9.0 — tclsh8.6-verified: a list subject flips list→string
    /// AND a pure byte-array subject flips bytearray→string, so nothing is
    /// transparent.
    #[test]
    fn arg_shimmer_expectation_string_map_subject_converts_bytearray_too() {
        crate::install_surfaces();
        let r = registry();
        let exp = arg_shimmer_expectation(&r, "string", &["map", "$m", "$s"], 2)
            .expect("string map subject must be a shimmer position");
        assert_eq!(exp.expected, TclType::String);
        assert!(!exp.is_transparent_from(TclType::ByteArray));
    }

    /// The `?-nocase?` option shifts `string map`'s positional arguments by
    /// one; the leading-option skip keeps the hints aligned: under
    /// `-nocase` (or C Tcl's accepted unique prefix `-noc`) index 2 is the
    /// mapping and index 3 the subject, while index 1 — the option word
    /// itself — carries no hint.
    #[test]
    fn arg_shimmer_expectation_string_map_nocase_shifts_positions() {
        crate::install_surfaces();
        let r = registry();
        for opt in ["-nocase", "-noc"] {
            let args = ["map", opt, "$m", "$s"];
            assert_eq!(
                arg_shimmer_expectation(&r, "string", &args, 1).map(|e| e.expected),
                None,
                "the {opt} option word must carry no hint"
            );
            assert_eq!(
                arg_shimmer_expectation(&r, "string", &args, 2).map(|e| e.expected),
                Some(TclType::List),
                "mapping under {opt}"
            );
            assert_eq!(
                arg_shimmer_expectation(&r, "string", &args, 3).map(|e| e.expected),
                Some(TclType::String),
                "subject under {opt}"
            );
        }
        // A value-taking option consumes its value word too: `string equal
        // -length $n $a $b` must not resolve $n (index 2) to any positional
        // hint (it is the option's value, not a positional argument).
        assert_eq!(
            arg_shimmer_expectation(&r, "string", &["equal", "-length", "$n", "$a", "$b"], 2)
                .map(|e| e.expected),
            None,
        );
    }

    /// Negatives verified on tclsh: subjects read via their string rep only
    /// (dual-ported — the intrep survives) carry NO shimmer hint. tclsh8.6:
    /// a list subject stays `list` through every one of these.
    #[test]
    fn arg_shimmer_expectation_dual_ported_string_subjects_have_no_hint() {
        crate::install_surfaces();
        let r = registry();
        for (sub, subject_index) in [
            ("compare", 1usize),
            ("compare", 2),
            ("equal", 1),
            ("equal", 2),
            ("match", 1),
            ("match", 2),
            ("repeat", 1),
            ("tolower", 1),
            ("toupper", 1),
            ("totitle", 1),
            ("trim", 1),
            ("trimleft", 1),
            ("trimright", 1),
            ("cat", 1),
            ("wordend", 1),
            ("wordstart", 1),
        ] {
            let got =
                arg_shimmer_expectation(&r, "string", &[sub, "$a", "$b", "$c"], subject_index)
                    .map(|e| e.expected);
            assert_eq!(got, None, "string {sub} arg {subject_index}");
        }
    }

    // --- is_uncommitted_first_conversion: TN (suppress — free first conversion)

    // --- is_uncommitted_first_conversion: TP (fire — genuine shimmer / error)
}
