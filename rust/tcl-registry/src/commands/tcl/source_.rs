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

//! `source` — evaluate a file or resource as a Tcl script.
//!
//! Tcl 8.4's SYNOPSIS documents three forms: the universal `source
//! fileName`, plus two forms restricted to classic (pre-OS X) Mac OS,
//! `source -rsrc resourceName ?fileName?` and `source -rsrcid resourceId
//! ?fileName?`, for sourcing code out of a Macintosh resource fork.
//! Neither Mac form survives into any later fetched SYNOPSIS — dropped
//! once Tcl 8.5 moved on from the classic-Mac build. `tcl-lsp` does not
//! model classic Mac OS as a dialect of its own, so the two forms are
//! recorded in `FORMS` below (gated `TCL84`) for hover/completion only,
//! not as `OptionSpec`s — see the `arity` field's own comment for why.
//! Tcl 8.4 has no `-encoding` option at all.
//!
//! Tcl 8.5 replaced the Mac forms with `-encoding encodingName`
//! (unchanged in wording through 9.1) and newly documented that a
//! leading BOM is ignored for a "unicode" encoding, and that omitting
//! `-encoding` assumes the platform's *system* encoding. Tcl 8.6's
//! source.htm is textually identical to 8.5's source.html (same two
//! forms, same BOM wording "(utf-8, unicode)", same system-encoding
//! default). Tcl 9.0 adds a separate `-nopkg fileName` form, which sources a
//! library file without package initialisation. It keeps the existing
//! `-encoding encodingName fileName` form, but its
//! prose shifts in two ways: the BOM paragraph spells
//! out the unicode-family encodings explicitly, "(utf-8, utf-16,
//! ucs-2)", instead of 8.5/8.6's vaguer "(utf-8, unicode)"; and — the one
//! genuine behavioural delta — omitting `-encoding` now assumes utf-8
//! unconditionally rather than the system encoding. Tcl 9.1's source.html
//! is textually identical to 9.0's, the same "no 9.1-specific delta"
//! shape `return_.rs`/`eval_.rs` document for their own commands.
//!
//! Every fetched version (8.4 through 9.1) documents the same
//! end-of-file behaviour, word for word: reading stops at the first
//! ASCII `^Z` (`\x1a`) byte on every platform, letting a sourced file
//! carry arbitrary trailing data after its Tcl script (a "scripted
//! document") — a restriction `read`/`gets` do not share.
//!
//! `source` is one of the K36322151 bans (no real per-request filesystem in
//! the iRules TMM data plane), so it is unreachable under `f5-irules`: its
//! surface below is `ALL_TCL` (no iRules row), so it is simply absent under
//! iRules — the ban falls straight out of that omission, with no separate
//! disable list, the same `ALL_TCL` convention `open`/`cd` rely on (see their
//! own specs).

use crate::prelude::*;
use tcl_cmd_core::{CmdError, prefix::OptionTable};
use tcl_dialect::model::{Family, SpecSurface, SurfaceQuery};

// Tcl 8.4's SYNOPSIS documents `source -rsrc resourceName ?fileName?` and
// `source -rsrcid resourceId ?fileName?` alongside the plain `source
// fileName` form — both restricted to classic (pre-OS X) Mac OS, both
// absent from every later version's SYNOPSIS. They are recorded here,
// gated `TCL84`, purely for hover/completion; see the `arity` comment on
// `spec()` for why they are not modelled as `OptionSpec`s, and note this
// codebase's own bytecode-VM `cmd_source` (`tcl-vm/src/command.rs`)
// implements only the plain and `-encoding` forms, never `-rsrc`/
// `-rsrcid`. Tcl 8.5 dropped both Mac forms outright and added
// `-encoding encodingName`, unchanged in wording through 9.1 — only its
// omitted-default behaviour shifts (see the `-encoding` `OptionSpec`
// below).
const FORMS: &[FormSpec] = &[
    FormSpec {
        synopsis: "source fileName",
        ..FormSpec::DEFAULT
    },
    FormSpec {
        synopsis: "source -encoding encodingName fileName",
        surface: Some(SpecSurface::TCL85_PLUS),
        ..FormSpec::DEFAULT
    },
    FormSpec {
        synopsis: "source -nopkg fileName",
        surface: Some(SpecSurface::TCL90_PLUS),
        ..FormSpec::DEFAULT
    },
    FormSpec {
        synopsis: "source -rsrc resourceName ?fileName?",
        surface: Some(SpecSurface::TCL84),
        ..FormSpec::DEFAULT
    },
    FormSpec {
        synopsis: "source -rsrcid resourceId ?fileName?",
        surface: Some(SpecSurface::TCL84),
        ..FormSpec::DEFAULT
    },
];

// `source`'s own action is a definite file read (never a write — it
// never modifies fileName itself). What the sourced script's own
// top-level commands then do is unenumerable from the raw argument
// words — exactly the same "unknowable statically" situation `eval`'s
// and `apply`'s specs face — so a second `Unknown`/no-reads/no-writes
// placeholder entry sits alongside the concrete `FileIo` read rather
// than folding an invented write onto it.
const SIDE_EFFECTS: &[SideEffect] = &[
    SideEffect {
        target: SideEffectTarget::FileIo,
        reads: true,
        ..SideEffect::DEFAULT
    },
    SideEffect {
        ..SideEffect::DEFAULT
    },
];

const OPTION_RELATIONS: &[OptionRelation] = &[OptionRelation {
    surface: Some(SpecSurface::TCL90_PLUS),
    ..OptionRelation::conflict(&[
        OptionTerm::Option("-encoding"),
        OptionTerm::Option("-nopkg"),
    ])
}];

const SURFACE: Option<&[SpecSurface]> = Some(SpecSurface::ALL_TCL);
const OPTIONS: &[OptionSpec] = &[
    OptionSpec {
        name: "-encoding",
        value: OptionValue::value("encodingName"),
        detail: "The character encoding of fileName's contents. Added in Tcl 8.5 — Tcl 8.4's source has no -encoding option. When omitted, Tcl 8.5 and 8.6 assume the platform's system encoding (see encoding system); Tcl 9.0 and 9.1 instead always assume utf-8.",
        surface: Some(SpecSurface::TCL85_PLUS),
        aliases: &[],
        lifecycle: Lifecycle::UNSPECIFIED,
        // Tcl's source parser requires the complete option
        // spelling; even the otherwise unique `-enc` is an
        // invalid option (tclsh 8.5/8.6/9.0).
        min_abbrev: Some(9),
        effect: None,
    },
    OptionSpec {
        name: "-nopkg",
        value: OptionValue::flag(),
        detail: "Source the file without package initialisation. Added in Tcl 9.0; unavailable in Tcl 8.x.",
        surface: Some(SpecSurface::TCL90_PLUS),
        aliases: &[],
        lifecycle: Lifecycle::UNSPECIFIED,
        // Likewise, Tcl 9 rejects `-nop` and accepts only the
        // complete `-nopkg` spelling.
        min_abbrev: Some(6),
        effect: None,
    },
];

/// Word positions after the command name in a valid `source` invocation.
pub struct SourceArgs {
    /// The file name word.
    pub file: usize,
    /// The explicit encoding name word, if supplied.
    pub encoding: Option<usize>,
    /// Tcl 9's `-nopkg`: the file is not recorded for `package files`.
    pub nopkg: bool,
}

/// Validate the release's source invocation. The option word is requested
/// only for a valid option-bearing arity.
///
/// # Errors
/// The arity is invalid for this release or the flag is not an exact match.
pub fn parse_source_args(
    version: TclVersion,
    argc: usize,
    flag: impl FnOnce() -> Vec<u8>,
) -> Result<SourceArgs, CmdError> {
    if argc == 1 {
        return Ok(SourceArgs {
            file: 0,
            encoding: None,
            nopkg: false,
        });
    }
    let usage = match version {
        TclVersion::V8_4 => "source fileName",
        TclVersion::V8_5 | TclVersion::V8_6 => "source ?-encoding name? fileName",
        TclVersion::V9_0 | TclVersion::V9_1 => "source ?-encoding encoding? fileName",
    };
    let encoding = match argc {
        2 => None,
        3 => Some(1),
        _ => return Err(CmdError::wrong_args(usage)),
    };
    let dialect = Some(SurfaceQuery::core(Family::Tcl, version.version_string()));
    // Tcl selects a single option table by the number of supplied words.
    let Some(option) = OPTIONS.iter().find(|option| {
        option.takes_value() == encoding.is_some() && option.supports_dialect(dialect, SURFACE)
    }) else {
        return Err(CmdError::wrong_args(usage));
    };
    OptionTable::exact_only("option", &[option.name]).index_of_in(&flag(), version)?;
    Ok(SourceArgs {
        file: argc - 1,
        encoding,
        nopkg: encoding.is_none(),
    })
}

/// Command spec for `source`.
pub fn spec() -> CommandSpec {
    CommandSpec {
        name: "source",
        runtime_backing: RuntimeBacking::shipped("source"),
        // Core Tcl 8.4-9.1 (present in every fetched manpage, only its
        // SYNOPSIS/option set shifts — see the module doc comment and FORMS
        // above). Unavailable under `f5-irules` because its surface is
        // `ALL_TCL` (no iRules row) — `source` is one of the K36322151 bans,
        // alongside `open`/`cd`/`exec`/`file`/ `glob`/… (no real per-request
        // filesystem in the TMM data plane) — so it is simply absent under
        // iRules, the same `ALL_TCL` convention `open`/`cd` rely on. Adding an
        // iRules row here would re-admit `source` under `f5-irules`, the exact
        // trap this omission avoids; there is no separate disable list.
        surface: SURFACE,
        traits: Traits::NOT_PROC_FACTORY
            | Traits::BYTE_COMPILED
            | Traits::LANGUAGE_KEYWORD
            | Traits::SOURCES_FILE
            // Evaluates another file's script in this interpreter, so that
            // file's commands can call back into whatever this one defines
            // — the signal `tcl_compiler::unit_scope` needs to stop
            // treating this file's own call sites as the complete caller
            // set.
            | Traits::LOADS_EXTERNAL_UNIT
            | Traits::DYNAMIC_EVAL_BODY
            | Traits::SAFE_INTERP_HIDDEN
            // fileName is unconditionally read and evaluated as Tcl code:
            // attacker influence over the path lets a caller redirect
            // execution to a file of its own choosing — the exact
            // downstream hazard `cd`'s own spec names `source` as a
            // victim of ("lets the caller redirect every later
            // relative-path operation (`source`, `open`, `exec`,
            // `glob`, …) to a directory of its choosing"). Shaped like
            // `apply` (a reference to code — a path — rather than "the
            // whole tail is literally concatenated script text"), so
            // this pairs with `TAINT_SINK` alone, deliberately not
            // `EVALUATES_CODE` — see `apply.rs`'s comment on that exact
            // distinction, which also keeps `source` off the
            // `eval`/`uplevel`-style hardcoded dynamic-barrier shortcut
            // in `tcl_compiler::side_effects::classify_side_effects` (it
            // keys on `EVALUATES_CODE`, not `TAINT_SINK`), so this
            // spec's own `SIDE_EFFECTS` above is the operative
            // classification there.
            | Traits::TAINT_SINK
            // Moving a `source` call across a proc boundary changes
            // behaviour: the sourced file's top-level commands run in
            // whichever frame calls it — a top-level `set` inside the
            // file creates or overwrites a *local* of the calling proc,
            // never a frame of its own — exactly like `eval`, not like
            // `apply`/`proc` (which do open a fresh frame). Drives the
            // frame-sensitivity union
            // (`CommandRegistry::is_frame_sensitive`), the inline-proc
            // code action's safety decline, and the memory-clobber /
            // may-escape classification `eval`/`uplevel` already get
            // from this same trait.
            | Traits::CREATES_BARRIER,
        // Positional-only count: always exactly 1 (fileName). Tcl 9's
        // `-nopkg fileName` and `-encoding encodingName fileName` are
        // separate forms; combining the options is rejected by the Tcl 9
        // parser. Every accepted modern shape still has exactly
        // one fileName positional word. Both runtimes validate the form
        // with `parse_source_args`. The registry's arity checker skips a
        // recognised *leading* options (`-encoding` and Tcl 9's `-nopkg`,
        // declared below) together with any value word before
        // counting positionals, so both accepted shapes reduce to this
        // same single positional. Tcl 8.4's SYNOPSIS additionally allows
        // an *optional* trailing fileName after `-rsrc`/`-rsrcid`
        // (classic Mac OS resource-fork sourcing, not modelled as an
        // `OptionSpec` — see FORMS above); this `exact(1)` does not
        // capture that 0-or-1 shape for the 8.4-only Mac forms, a known,
        // deliberate gap given how obscure and platform-locked that
        // syntax is (and that this project's own VM never implements
        // it).
        arity: Arity::exact(1),
        return_type: Some(TclType::String),
        side_effects: SIDE_EFFECTS,
        // C Tcl compares the option by its full spelling.
        prefix_matching: PrefixMatching::Strict,
        options: OPTIONS,
        option_relations: OPTION_RELATIONS,
        hover: Some(HoverSnippet {
            summary: "Evaluate a file or resource as a Tcl script.",
            synopsis: &[
                "source fileName",
                "source -encoding encodingName fileName",
                "source -nopkg fileName",
            ],
            snippet: "Reads fileName from disk and evaluates its contents as a Tcl script in the caller's own context — inside a proc body, the file's top-level commands run in that proc's frame exactly as if they had been typed there directly, so a top-level `set` in the file can create or overwrite a local variable of the calling proc. The command's own result is the result of the last command executed in the file; if the file raises an error, source propagates it unchanged. A return at the file's top level does not unwind past source itself — it only ends the file early, and source returns normally with the returned value, letting a sourced file guard itself with an early return (e.g. a compatibility check) without also unwinding the caller. Inside the sourced file, info script reports the path currently being sourced.\n\nReading stops at the first ASCII ^Z (0x1A) byte on every platform, so a Tcl script can be followed by arbitrary binary or data content in the same file (a \"scripted document\"); read and gets have no such restriction.\n\nSince Tcl 8.5, -encoding selects the character encoding fileName is decoded with, and a leading byte-order mark is silently stripped whenever the effective encoding is a Unicode one. When -encoding is omitted, Tcl 8.5 and 8.6 fall back to the platform's system encoding; Tcl 9.0 and 9.1 instead always assume utf-8. Tcl 9.0 also adds -nopkg for library sourcing that must bypass package initialisation. Tcl 8.4 has no -encoding option at all, and instead supports two Macintosh-only forms, source -rsrc resourceName ?fileName? and source -rsrcid resourceId ?fileName?, for sourcing code out of a classic Mac OS resource fork; both were dropped in Tcl 8.5.\n\n**Security**: fileName is read and executed unconditionally, so attacker influence over the path lets a caller redirect execution to a file of its own choosing — treat a non-literal fileName the same as eval of arbitrary code, and validate it against a known-good set before sourcing.",
            source: "Tcl source(n)",
            examples: "source config.tcl\nsource -encoding utf-8 helpers.tcl\n# Tcl 9 library loader: do not re-enter package initialisation.\nsource -nopkg library.tcl\n\nforeach lib {utils.tcl widgets.tcl} {\n    source $lib\n}",
            return_value: "The result of the last command executed in the sourced file, or the value a top-level return in that file supplied (without unwinding past source itself). Propagates any error the script raises.",
        }),
        forms: FORMS,
        analyser_hook: Some(crate::hooks::AnalyserHookId::Source),
        ..CommandSpec::DEFAULT
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tcl_dialect::model::SpecSurface;

    #[test]
    fn nopkg_is_a_tcl9_only_flag_without_a_value() {
        let source = spec();
        let nopkg = source
            .options
            .iter()
            .find(|option| option.name == "-nopkg")
            .expect("Tcl 9 source -nopkg option");
        assert!(matches!(nopkg.value, OptionValue::Flag));
        assert_eq!(nopkg.surface, Some(SpecSurface::TCL90_PLUS));
        assert_eq!(nopkg.min_abbrev, Some(6));

        let encoding = source
            .options
            .iter()
            .find(|option| option.name == "-encoding")
            .expect("source -encoding option");
        assert_eq!(encoding.min_abbrev, Some(9));
    }

    #[test]
    fn tcl9_source_forms_do_not_combine_encoding_and_nopkg() {
        let source = spec();
        let synopsis = source.hover.expect("source hover").synopsis;
        assert!(synopsis.contains(&"source -encoding encodingName fileName"));
        assert!(synopsis.contains(&"source -nopkg fileName"));
        assert!(!synopsis.contains(&"source ?-encoding encodingName? ?-nopkg? fileName"));
    }

    #[test]
    fn tcl9_source_declares_encoding_nopkg_conflict() {
        let source = spec();
        let constraint = source
            .option_relations
            .first()
            .expect("source option constraint");
        assert_eq!(constraint.describe(), "option_conflict {-encoding -nopkg}");
        assert_eq!(constraint.surface, Some(SpecSurface::TCL90_PLUS));
    }
}
