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

//! `clock` — time and date operations.
use tcl_dialect::model::SpecSurface;
use tcl_registry::prelude::*;

const FORMS: &[FormSpec] = &[FormSpec {
    synopsis: "clock subcommand ?arg ...?",
    ..FormSpec::DEFAULT
}];

// Calendar conversions can observe the host time-zone/locale database, Tcl's
// loaded clock packages, and environment-backed variables such as `env(TZ)`.
// The exact footprint varies by Tcl release and options, so the result key
// keeps the conservative union while the ordinary effect footprint remains
// undeclared.
const CLOCK_CONTEXT_DOMAINS: &[WorldStateDomain] = &[
    WorldStateDomain::HostCapabilities,
    WorldStateDomain::PackageState,
    WorldStateDomain::VariableStore,
];
const VERSIONED_CLOCK_CONTEXT_RESULT: SubCommand = SubCommand {
    result_stability: tcl_registry::knowledge::Knowledge::Partial(
        ResultStability::ReadsVersionedWorld(CLOCK_CONTEXT_DOMAINS),
    ),
    ..SubCommand::DEFAULT
};

// C8.6's TclClockInit/TclMakeEnsemble installs these reading hooks; the
// C9.0/C9.1 clock maps retain the same four targets and present hooks.
// This records registration, not opcode acceptance or handler effects.
macro_rules! clock_reading_compiler {
    ($member:literal, $reading:ident) => {
        tcl_registry::native_compilation::NativeCompilationSpec {
            grammar: tcl_registry::native_compilation::NativeCompilationGrammar::WithImplementationPath {
                compiler: &tcl_registry::native_compilation::NativeCompilationSpec {
                    grammar: tcl_registry::native_compilation::NativeCompilationGrammar::ClockReading(
                        tcl_registry::native_compilation::NativeClockReading::$reading,
                    ),
                    operation: tcl_registry::SemanticOperationId::Invoke,
                    body: tcl_registry::native_compilation::NativeBodyCompilation::Inherit,
                },
                lookups: &[
                    tcl_registry::native_compilation::NativeCompilerImplementationLookup {
                        ensemble: "::clock",
                        member: $member,
                        slot: concat!("::tcl::clock::", $member),
                        command: "clock",
                        prepended: &[$member],
                    },
                ],
                implementation_from: TclVersion::V8_6,
                monolithic_no_hook_before: false,
            },
            operation: tcl_registry::SemanticOperationId::Invoke,
            body: tcl_registry::native_compilation::NativeBodyCompilation::Inherit,
        }
    };
}

// C9.0/C9.1 TclClockInit gives the add, format and scan workers
// TclCompileBasicMin1ArgCmd, a named invocation of the worker. C8.6's map
// already names the same slots, but clock.tcl defines them as procedures, so
// the 8.6 worker has no compile hook (tclsh 8.6.18 disassembles `clock
// format 0` to `invokeReplace 3 2` on `::tcl::clock::format`).
macro_rules! clock_basic_compiler {
    ($member:literal) => {
        tcl_registry::native_compilation::NativeCompilationSpec {
            grammar: tcl_registry::native_compilation::NativeCompilationGrammar::NamedEnsembleInvocation {
                lookup: &tcl_registry::native_compilation::NativeCompilerImplementationLookup {
                    ensemble: "::clock",
                    member: $member,
                    slot: concat!("::tcl::clock::", $member),
                    command: "clock",
                    prepended: &[$member],
                },
                implementation_from: TclVersion::V8_6,
                hook_from: TclVersion::V9_0,
                arity: Arity::at_least(1),
                later_arity: None,
            },
            operation: tcl_registry::SemanticOperationId::Invoke,
            body: tcl_registry::native_compilation::NativeBodyCompilation::Inherit,
        }
    };
}

const FORMAT_FORMAT_OPTION: OptionSpec = OptionSpec {
    name: "-format",
    // The value is the `clock` field string, not a generic value: the
    // `ArgRole::FormatString` role is what lets the LSP find it without
    // naming `clock`; the *family* comes from the
    // subcommand's `format_string_type`.
    value: OptionValue::Takes(OptionArg {
        role: ArgRole::FormatString,
        hint: "format",
        ..OptionArg::DEFAULT
    }),
    detail: "strftime-style output format string (default \"%a %b %d %H:%M:%S %Z %Y\").",
    surface: None,
    aliases: &[],
    lifecycle: Lifecycle::UNSPECIFIED,
    min_abbrev: None,
    effect: None,
};

const FORMAT_GMT_OPTION: OptionSpec = OptionSpec {
    name: "-gmt",
    value: OptionValue::boolean(),
    detail: "Format in UTC instead of the local time zone; superseded by -timezone :UTC but still accepted.",
    surface: None,
    aliases: &[],
    lifecycle: Lifecycle::UNSPECIFIED,
    min_abbrev: None,
    effect: None,
};

const FORMAT_LOCALE_OPTION: OptionSpec = OptionSpec {
    name: "-locale",
    value: OptionValue::value("locale"),
    detail: "Locale for month / day-of-week names and the other locale-dependent format groups (%a, %c, ...).",
    surface: Some(SpecSurface::TCL85_PLUS),
    aliases: &[],
    lifecycle: Lifecycle::UNSPECIFIED,
    min_abbrev: None,
    effect: None,
};

const FORMAT_TIMEZONE_OPTION: OptionSpec = OptionSpec {
    name: "-timezone",
    value: OptionValue::value("tz"),
    detail: "Time zone to format the value in.",
    surface: Some(SpecSurface::TCL85_PLUS),
    aliases: &[],
    lifecycle: Lifecycle::UNSPECIFIED,
    min_abbrev: None,
    effect: None,
};

/// Options accepted by `clock format`.
///
/// Tcl 8.4's `clock format` only ever took `-format`/`-gmt`
/// (`clock format clockValue ?-format string? ?-gmt boolean?`);
/// `-locale`/`-timezone` arrived with the Tcl 8.5 clock rewrite
/// (TIP 173). `clock format` never takes `-base` or `-validate` —
/// those are `clock scan`-only.
static FORMAT_OPTIONS: &[OptionSpec] = &[
    FORMAT_FORMAT_OPTION,
    FORMAT_GMT_OPTION,
    FORMAT_LOCALE_OPTION,
    FORMAT_TIMEZONE_OPTION,
];

/// `::tcl::clock::ParseFormatArgs` takes all four wherever it exists
/// (tclsh 8.5 and 8.6: `must be -format, -gmt, -locale, or -timezone`), so
/// no option narrows the worker's own surface.
static PARSE_FORMAT_ARGS_OPTIONS: &[OptionSpec] = &[
    FORMAT_FORMAT_OPTION,
    FORMAT_GMT_OPTION,
    OptionSpec {
        surface: None,
        ..FORMAT_LOCALE_OPTION
    },
    OptionSpec {
        surface: None,
        ..FORMAT_TIMEZONE_OPTION
    },
];

/// Options accepted by `clock scan`.
///
/// Tcl 8.4's `clock scan` only ever took `-base`/`-gmt` and always used
/// the free-form parser (`clock scan dateString ?-base clockVal? ?-gmt
/// boolean?`); `-format` (strict-format scanning), `-locale`, and
/// `-timezone` arrived with the Tcl 8.5 clock rewrite (TIP 173).
/// `-validate` is Tcl 9.0+ (TIP 688).
///
/// Tcl 8.5 accepts a prefix but then tests for the full spelling
/// (`library/clock.tcl`, `saw(-format)`), so `-f` selects the free-form
/// scanner. Hence the full-length `min_abbrev`; `clock add` tests likewise.
static SCAN_OPTIONS: &[OptionSpec] = &[
    OptionSpec {
        name: "-base",
        value: OptionValue::value("seconds"),
        detail: "Base date/time used to fill in fields the input string doesn't specify.",
        surface: None,
        aliases: &[],
        lifecycle: Lifecycle::UNSPECIFIED,
        min_abbrev: None,
        effect: None,
    },
    OptionSpec {
        name: "-format",
        // As for `clock format` — the role locates the field string, the
        // subcommand's `format_string_type` names its family.
        value: OptionValue::Takes(OptionArg {
            role: ArgRole::ScanFormat,
            hint: "format",
            ..OptionArg::DEFAULT
        }),
        detail: "Explicit input format string for strict parsing; omitting it falls back to the deprecated free-form scanner.",
        surface: Some(SpecSurface::TCL85_PLUS),
        aliases: &[],
        lifecycle: Lifecycle::UNSPECIFIED,
        min_abbrev: Some(7),
        effect: None,
    },
    OptionSpec {
        name: "-gmt",
        value: OptionValue::boolean(),
        detail: "Interpret the input as UTC instead of local time; superseded by -timezone :UTC but still accepted.",
        surface: None,
        aliases: &[],
        lifecycle: Lifecycle::UNSPECIFIED,
        min_abbrev: Some(4),
        effect: None,
    },
    OptionSpec {
        name: "-locale",
        value: OptionValue::value("locale"),
        detail: "Locale for month / day-of-week names.",
        surface: Some(SpecSurface::TCL85_PLUS),
        aliases: &[],
        lifecycle: Lifecycle::UNSPECIFIED,
        min_abbrev: Some(7),
        effect: None,
    },
    OptionSpec {
        name: "-timezone",
        value: OptionValue::value("tz"),
        detail: "Time zone for interpretation.",
        surface: Some(SpecSurface::TCL85_PLUS),
        aliases: &[],
        lifecycle: Lifecycle::UNSPECIFIED,
        min_abbrev: Some(9),
        effect: None,
    },
    // `-validate` is Tcl 9.0+ (TIP 688).
    OptionSpec {
        name: "-validate",
        value: OptionValue::boolean(),
        detail: "When true (the default), an out-of-range field (e.g. day 31 in a 30-day month) raises an error; when false, it is clamped into range instead.",
        surface: Some(SpecSurface::TCL90_PLUS),
        aliases: &[],
        lifecycle: Lifecycle::UNSPECIFIED,
        min_abbrev: None,
        effect: None,
    },
];

/// Options accepted by `clock add`: time-zone/locale/UTC context for the
/// arithmetic, present since the subcommand's own Tcl 8.5 debut (TIP 173).
/// `clock add` never takes `-base`, `-format`, or `-validate`.
static ADD_OPTIONS: &[OptionSpec] = &[
    OptionSpec {
        name: "-gmt",
        value: OptionValue::boolean(),
        detail: "Do the arithmetic in UTC instead of the local time zone; superseded by -timezone :UTC but still accepted.",
        surface: None,
        aliases: &[],
        lifecycle: Lifecycle::UNSPECIFIED,
        min_abbrev: Some(4),
        effect: None,
    },
    OptionSpec {
        name: "-locale",
        value: OptionValue::value("locale"),
        detail: "Locale used to resolve month/weekday names.",
        surface: None,
        aliases: &[],
        lifecycle: Lifecycle::UNSPECIFIED,
        min_abbrev: Some(7),
        effect: None,
    },
    OptionSpec {
        name: "-timezone",
        value: OptionValue::value("tz"),
        detail: "Time zone the calendar arithmetic (days/weekdays/weeks/months/years) is done in.",
        surface: None,
        aliases: &[],
        lifecycle: Lifecycle::UNSPECIFIED,
        min_abbrev: Some(9),
        effect: None,
    },
];

/// Options accepted by `clock clicks`: two obsolete boolean synonyms for
/// `clock milliseconds`/`clock microseconds`. `-milliseconds` dates to
/// Tcl 8.4 (`clock clicks ?-milliseconds?`); `-microseconds` was added
/// alongside `clock microseconds` itself in the Tcl 8.5 clock rewrite
/// (TIP 173).
static CLICKS_OPTIONS: &[OptionSpec] = &[
    OptionSpec {
        name: "-milliseconds",
        value: OptionValue::flag(),
        detail: "Return the same value as `clock milliseconds` instead of the raw high-resolution counter.",
        surface: None,
        aliases: &[],
        lifecycle: Lifecycle::UNSPECIFIED,
        min_abbrev: None,
        effect: None,
    },
    OptionSpec {
        name: "-microseconds",
        value: OptionValue::flag(),
        detail: "Return the same value as `clock microseconds` instead of the raw high-resolution counter.",
        surface: Some(SpecSurface::TCL85_PLUS),
        aliases: &[],
        lifecycle: Lifecycle::UNSPECIFIED,
        min_abbrev: None,
        effect: None,
    },
];

/// Legal `unit` words for `clock add`'s repeating `count unit` pairs —
/// shared across every pair position since the same vocabulary applies
/// throughout. `weekdays` (skipping Saturday and Sunday) was added in
/// Tcl 9.0 — absent from the 8.6.18 clock.n unit list ("seconds, minutes,
/// hours, days, weeks, months, or years") and first appears in the 9.0.4
/// page's list ("seconds, minutes, hours, days, weekdays, weeks, months,
/// or years"); the other seven date to `clock add`'s own Tcl 8.5 debut
/// (TIP 173, the clock rewrite) — none of them exist in Tcl 8.4, which
/// has no `clock add` at all.
const ADD_UNIT_VALUES: &[ArgValue] = &[
    ArgValue {
        value: "seconds",
        detail: "Seconds.",
        ..ArgValue::DEFAULT
    },
    ArgValue {
        value: "minutes",
        detail: "Minutes (60 seconds).",
        ..ArgValue::DEFAULT
    },
    ArgValue {
        value: "hours",
        detail: "Hours (3600 seconds).",
        ..ArgValue::DEFAULT
    },
    ArgValue {
        value: "days",
        detail: "Days (86400 seconds).",
        ..ArgValue::DEFAULT
    },
    ArgValue {
        value: "weekdays",
        detail: "Weekdays (skipping Saturday and Sunday).",
        min_tcl: Some(TclVersion::V9_0),
        ..ArgValue::DEFAULT
    },
    ArgValue {
        value: "weeks",
        detail: "Weeks (7 days).",
        ..ArgValue::DEFAULT
    },
    ArgValue {
        value: "months",
        detail: "Calendar months (clamped to the last day of a shorter target month).",
        ..ArgValue::DEFAULT
    },
    ArgValue {
        value: "years",
        detail: "Calendar years (clamped to the last day of a shorter target month, e.g. leap-day arithmetic).",
        ..ArgValue::DEFAULT
    },
];

static SUBCOMMANDS: &[SubCommand] = &[
    SubCommand {
        name: "add",
        native_compilation: Some(clock_basic_compiler!("add")),
        // Added in Tcl 8.5 (the clock rewrite, TIP 173); the `weekdays`
        // unit (see `ADD_UNIT_VALUES`) followed in Tcl 9.0, not 8.6 (the
        // 8.6.18 clock.n page's unit list has no `weekdays`; it first
        // appears in the 9.0.4 page).
        surface: Some(SpecSurface::TCL85_PLUS),
        arity: Arity::stepped(1, Arity::UNLIMITED, 2),
        detail: "Add duration to a time.",
        synopsis: "clock add timeVal ?count unit ...?",
        return_type: Some(TclType::Int),
        options: ADD_OPTIONS,
        option_prefix_words: 1,
        // `timeVal` is index 0; each `count unit` pair follows as
        // (integer, unit-word), so the enumerable `unit` words land at
        // 2, 4, 6, and 8 — not at the `count` slots (1, 3, 5, 7).
        arg_values: &[
            (2, ADD_UNIT_VALUES),
            (4, ADD_UNIT_VALUES),
            (6, ADD_UNIT_VALUES),
            (8, ADD_UNIT_VALUES),
        ],
        semantics: SemanticsDeclaration::Declared(
            &tcl_registry::value_transfer::builtins::PLATFORM_DECIDED,
        ),
        ..VERSIONED_CLOCK_CONTEXT_RESULT
    },
    SubCommand {
        name: "clicks",
        native_compilation: Some(clock_reading_compiler!("clicks", Clicks)),
        arity: Arity::new(0, 1),
        detail: "Return hi-res clock value.",
        synopsis: "clock clicks ?-milliseconds? ?-microseconds?",
        options: CLICKS_OPTIONS,
        return_type: Some(TclType::Int),
        semantics: SemanticsDeclaration::Declared(
            &tcl_registry::value_transfer::builtins::PLATFORM_DECIDED,
        ),
        ..SubCommand::VOLATILE_RESULT
    },
    SubCommand {
        name: "format",
        native_compilation: Some(clock_basic_compiler!("format")),
        arity: Arity::stepped(1, Arity::UNLIMITED, 2),
        detail: "Format a time value.",
        synopsis: "clock format timeVal ?-option value ...?",
        options: FORMAT_OPTIONS,
        option_prefix_words: 1,
        // Populates the `format_string_type` field: the
        // family of this call's format string. Paired with the
        // `FormatString` / `ScanFormat` argument role that locates the
        // word, it is the whole registry answer the LSP needs.
        format_string_type: Some(FormatType::Clock),
        return_type: Some(TclType::String),
        semantics: SemanticsDeclaration::Declared(
            &tcl_registry::value_transfer::builtins::PLATFORM_DECIDED,
        ),
        ..VERSIONED_CLOCK_CONTEXT_RESULT
    },
    SubCommand {
        name: "microseconds",
        native_compilation: Some(clock_reading_compiler!("microseconds", Microseconds)),
        // Added in Tcl 8.5 (TIP 173).
        surface: Some(SpecSurface::TCL85_PLUS),
        arity: Arity::exact(0),
        detail: "Return current time in microseconds.",
        synopsis: "clock microseconds",
        return_type: Some(TclType::Int),
        semantics: SemanticsDeclaration::Declared(
            &tcl_registry::value_transfer::builtins::PLATFORM_DECIDED,
        ),
        ..SubCommand::VOLATILE_RESULT
    },
    SubCommand {
        name: "milliseconds",
        native_compilation: Some(clock_reading_compiler!("milliseconds", Milliseconds)),
        // Added in Tcl 8.5 (TIP 173).
        surface: Some(SpecSurface::TCL85_PLUS),
        arity: Arity::exact(0),
        detail: "Return current time in milliseconds.",
        synopsis: "clock milliseconds",
        return_type: Some(TclType::Int),
        semantics: SemanticsDeclaration::Declared(
            &tcl_registry::value_transfer::builtins::PLATFORM_DECIDED,
        ),
        ..SubCommand::VOLATILE_RESULT
    },
    SubCommand {
        name: "monotonic",
        native_compilation: Some(clock_reading_compiler!("monotonic", Monotonic)),
        // Added in Tcl 9.1 — absent from the Tcl 9.0 synopsis and
        // description, present in 9.1's.  A genuinely new subcommand,
        // not merely a documentation change, so it needs its own
        // single-bit gate rather than TCL90_PLUS.
        surface: Some(SpecSurface::TCL91),
        arity: Arity::exact(0),
        detail: "Return current monotonic clock value in microseconds.",
        synopsis: "clock monotonic",
        return_type: Some(TclType::Int),
        semantics: SemanticsDeclaration::Declared(
            &tcl_registry::value_transfer::builtins::PLATFORM_DECIDED,
        ),
        ..SubCommand::VOLATILE_RESULT
    },
    SubCommand {
        name: "scan",
        native_compilation: Some(clock_basic_compiler!("scan")),
        arity: Arity::stepped(1, Arity::UNLIMITED, 2),
        detail: "Parse a date/time string.",
        synopsis: "clock scan inputString ?-option value ...?",
        return_type: Some(TclType::Int),
        options: SCAN_OPTIONS,
        option_prefix_words: 1,
        // Populates the `format_string_type` field: the
        // family of this call's format string. Paired with the
        // `FormatString` / `ScanFormat` argument role that locates the
        // word, it is the whole registry answer the LSP needs.
        format_string_type: Some(FormatType::Clock),
        semantics: SemanticsDeclaration::Declared(
            &tcl_registry::value_transfer::builtins::PLATFORM_DECIDED,
        ),
        ..SubCommand::VOLATILE_RESULT
    },
    SubCommand {
        name: "seconds",
        native_compilation: Some(clock_reading_compiler!("seconds", Seconds)),
        arity: Arity::exact(0),
        detail: "Return current time in seconds.",
        synopsis: "clock seconds",
        return_type: Some(TclType::Int),
        semantics: SemanticsDeclaration::Declared(
            &tcl_registry::value_transfer::builtins::PLATFORM_DECIDED,
        ),
        ..SubCommand::VOLATILE_RESULT
    },
];

/// Command-level `clock format`/`clock scan` options — surfaced at the
/// command level (before the subcommand word is resolved) for completion
/// consistency; `FORMAT_OPTIONS`/`SCAN_OPTIONS` carry the precise
/// per-subcommand set (`clock format` never takes `-base`/`-validate`;
/// `clock scan` alone takes `-validate`).  Each entry's `dialects` here is
/// the earliest version at which *any* subcommand accepts that flag, since
/// this flattened list can't itself distinguish which subcommand is being
/// completed.
const CMD_OPTIONS: &[OptionSpec] = &[
    OptionSpec {
        name: "-base",
        value: OptionValue::value("timeVal"),
        detail: "Base time for relative scanning.",
        surface: None,
        aliases: &[],
        lifecycle: Lifecycle::UNSPECIFIED,
        min_abbrev: None,
        effect: None,
    },
    OptionSpec {
        name: "-format",
        value: OptionValue::value("format"),
        detail: "strftime-style format string.",
        surface: None,
        aliases: &[],
        lifecycle: Lifecycle::UNSPECIFIED,
        min_abbrev: None,
        effect: None,
    },
    OptionSpec {
        name: "-gmt",
        value: OptionValue::boolean(),
        detail: "Use GMT instead of local time.",
        surface: None,
        aliases: &[],
        lifecycle: Lifecycle::UNSPECIFIED,
        min_abbrev: None,
        effect: None,
    },
    // `-locale`/`-timezone` arrived with the Tcl 8.5 clock rewrite
    // (TIP 173) — absent from both `clock format` and `clock scan` in
    // Tcl 8.4. This duplicate table had drifted to `surface: None`,
    // silently offering both under an 8.4 dialect filter.
    OptionSpec {
        name: "-locale",
        value: OptionValue::value("locale"),
        detail: "Locale for month/day names.",
        surface: Some(SpecSurface::TCL85_PLUS),
        aliases: &[],
        lifecycle: Lifecycle::UNSPECIFIED,
        min_abbrev: None,
        effect: None,
    },
    OptionSpec {
        name: "-timezone",
        value: OptionValue::value("zone"),
        detail: "Time zone for conversion.",
        surface: Some(SpecSurface::TCL85_PLUS),
        aliases: &[],
        lifecycle: Lifecycle::UNSPECIFIED,
        min_abbrev: None,
        effect: None,
    },
    // `-validate` is Tcl 9.0+, same as `SCAN_OPTIONS`'s entry above — this
    // duplicate table had drifted to `surface: None`, silently omitting the
    // gate for the top-level (pre-subcommand-resolution) completion/hover path.
    OptionSpec {
        name: "-validate",
        value: OptionValue::boolean(),
        detail: "Validate date fields strictly (Tcl 9.0+).",
        surface: Some(SpecSurface::TCL90_PLUS),
        aliases: &[],
        lifecycle: Lifecycle::UNSPECIFIED,
        min_abbrev: None,
        effect: None,
    },
];

pub fn spec() -> CommandSpec {
    CommandSpec {
        name: "clock",
        // tclsh 8.4 to 9.1: finishes normally or raises an error.
        completion: tcl_registry::knowledge::Knowledge::Partial(
            tcl_registry::completion::CompletionDescriptor::NORMAL_OR_ERROR,
        ),
        // Native compileProc registration: pinned C Tcl 8.4.20–9.1.0 tclBasic.c.
        native_compilation: Some(tcl_registry::native_compilation::NativeCompilationSpec {
            grammar: tcl_registry::native_compilation::NativeCompilationGrammar::HookFrom(
                tcl_dialect::TclVersion::V8_6,
            ),
            operation: tcl_registry::SemanticOperationId::Invoke,
            body: tcl_registry::native_compilation::NativeBodyCompilation::Inherit,
        }),
        runtime_backing: RuntimeBacking::shipped("clock"),
        surface: Some(SpecSurface::ALL_TCL_AND_IRULES),
        traits: Traits::BYTE_COMPILED | Traits::CSE_CANDIDATE,
        arity: Arity::at_least(1),
        subcommands: SUBCOMMANDS,
        options: CMD_OPTIONS,
        hover: Some(HoverSnippet {
            summary: "Obtain and manipulate dates and times.",
            synopsis: &[
                "clock add timeVal ?count unit ...?",
                "clock clicks ?-milliseconds? ?-microseconds?",
                "clock format timeVal ?-option value ...?",
                "clock microseconds",
                "clock milliseconds",
                "clock monotonic",
                "clock scan inputString ?-option value ...?",
                "clock seconds",
            ],
            snippet: "`clock seconds`, `clock milliseconds`, `clock microseconds`, and `clock clicks` read the current wall-clock time; `clock monotonic` (Tcl 9.1+) instead reads a clock guaranteed never to run backwards, unlike wall-clock time which can jump on an NTP correction. `clock format` converts a seconds-since-epoch value to text and `clock scan` parses text back into one; `clock add` performs calendar-aware arithmetic on a seconds value (day/week arithmetic preserves local time across DST transitions; month/year arithmetic clamps to the last day of a shorter target month). Before the Tcl 8.5 clock rewrite (TIP 173), `clock format` accepted only -format/-gmt and `clock scan` accepted only -base/-gmt, always via free-form parsing, and there was no `clock add`/`clock microseconds`/`clock milliseconds` at all — `-locale`, `-timezone`, and `clock scan`'s strict -format parsing all arrived with that rewrite. `-validate` (Tcl 9.0+, TIP 688) controls whether an out-of-range field during a strict `clock scan` raises an error (the default) or is clamped into range.",
            source: "Tcl clock(n)",
            examples: "clock format [clock seconds] -format {%Y-%m-%d %H:%M:%S}\nclock scan {2024-01-15} -format {%Y-%m-%d}\nclock add [clock seconds] 1 day -timezone :UTC",
            return_value: "An integer for seconds, milliseconds, microseconds, clicks, monotonic, scan, and add; a formatted string for format.",
        }),
        forms: FORMS,
        semantics: SemanticsDeclaration::Declared(
            &tcl_registry::value_transfer::builtins::PLATFORM_DECIDED,
        ),
        ..CommandSpec::DEFAULT
    }
}

pub fn parse_format_args_spec() -> CommandSpec {
    CommandSpec {
        name: "tcl::clock::ParseFormatArgs",
        hover: Some(HoverSnippet {
            summary: "Parse options for Tcl's clock formatter.",
            synopsis: &[
                "::tcl::clock::ParseFormatArgs seconds ?-format string? ?-gmt boolean? ?-locale locale? ?-timezone zone?",
            ],
            snippet: "Internal Tcl 8.5 and 8.6 clock worker. Validates the time argument and clock format options, then returns the selected format, locale and timezone settings to the Tcl clock library.",
            source: "Tcl 8.5/8.6 generic/tclClock.c: ClockParseformatargsObjCmd",
            examples: "info commands ::tcl::clock::ParseFormatArgs",
            return_value: "A list of parsed format, locale and timezone settings.",
        }),
        native_compilation: Some(tcl_registry::native_compilation::NativeCompilationSpec {
            grammar: tcl_registry::native_compilation::NativeCompilationGrammar::NoHook,
            operation: tcl_registry::SemanticOperationId::Invoke,
            body: tcl_registry::native_compilation::NativeBodyCompilation::Inherit,
        }),
        runtime_backing: RuntimeBacking::shipped("tcl::clock::ParseFormatArgs"),
        surface: Some(SpecSurface::TCL85_86),
        arity: Arity::stepped(1, Arity::UNLIMITED, 2),
        options: PARSE_FORMAT_ARGS_OPTIONS,
        option_prefix_words: 1,
        return_type: Some(TclType::List),
        ..CommandSpec::DEFAULT
    }
}

pub fn get_date_fields_spec() -> CommandSpec {
    CommandSpec {
        name: "tcl::clock::GetDateFields",
        hover: Some(HoverSnippet {
            summary: "Compute the date fields used by Tcl's clock formatter.",
            synopsis: &["::tcl::clock::GetDateFields seconds tzdata changeover"],
            snippet: "Internal Tcl 8.5 and 8.6 clock worker. Converts Posix seconds using timezone transition data and a Gregorian calendar changeover Julian day. Returns a dictionary containing the time and calendar fields needed by clock format.",
            source: "Tcl 8.5/8.6 generic/tclClock.c: ClockGetdatefieldsObjCmd",
            examples: "info commands ::tcl::clock::GetDateFields",
            return_value: "A dictionary of date and timezone fields.",
        }),
        native_compilation: Some(tcl_registry::native_compilation::NativeCompilationSpec {
            grammar: tcl_registry::native_compilation::NativeCompilationGrammar::NoHook,
            operation: tcl_registry::SemanticOperationId::Invoke,
            body: tcl_registry::native_compilation::NativeBodyCompilation::Inherit,
        }),
        runtime_backing: RuntimeBacking::shipped("tcl::clock::GetDateFields"),
        surface: Some(SpecSurface::TCL85_86),
        arity: Arity::exact(3),
        return_type: Some(TclType::Dict),
        ..CommandSpec::DEFAULT
    }
}

pub fn getenv_spec() -> CommandSpec {
    CommandSpec {
        name: "tcl::clock::getenv",
        hover: Some(HoverSnippet {
            summary: "Read a process environment value for Tcl's clock library.",
            synopsis: &["::tcl::clock::getenv name"],
            snippet: "Internal Tcl clock worker. Reads the named process environment variable and returns its value, or an empty string if it is unset.",
            source: "Tcl generic/tclClock.c: ClockGetenvObjCmd",
            examples: "info commands ::tcl::clock::getenv",
            return_value: "The process environment value, or an empty string.",
        }),
        native_compilation: Some(tcl_registry::native_compilation::NativeCompilationSpec {
            grammar: tcl_registry::native_compilation::NativeCompilationGrammar::NoHook,
            operation: tcl_registry::SemanticOperationId::Invoke,
            body: tcl_registry::native_compilation::NativeBodyCompilation::Inherit,
        }),
        runtime_backing: RuntimeBacking::shipped("tcl::clock::getenv"),
        surface: Some(SpecSurface::TCL85_PLUS),
        arity: Arity::exact(1),
        return_type: Some(TclType::String),
        ..CommandSpec::DEFAULT
    }
}

/// Tcl 9's `GetDateFields` names a time zone whose table it reads from
/// `::tcl::clock::TZData`.
pub fn get_date_fields_zone_spec() -> CommandSpec {
    CommandSpec {
        hover: Some(HoverSnippet {
            synopsis: &["::tcl::clock::GetDateFields seconds timezone changeover"],
            snippet: "Internal Tcl 9 clock worker. Converts Posix seconds using the transition table ::tcl::clock::TZData holds for the time zone and a Gregorian calendar changeover Julian day. Returns a dictionary containing the time and calendar fields.",
            source: "Tcl 9 generic/tclClock.c: ClockGetdatefieldsObjCmd",
            ..get_date_fields_spec().hover.expect("clock worker hover")
        }),
        surface: Some(SpecSurface::TCL90_PLUS),
        ..get_date_fields_spec()
    }
}

/// Tcl 9's state-preserving `catch` for its clock library.
pub fn safe_catch_spec() -> CommandSpec {
    library_worker_spec(
        "tcl::clock::catch",
        HoverSnippet {
            summary: "Catch a script without disturbing the interpreter's error state.",
            synopsis: &["::tcl::clock::catch script ?resultVarName? ?optionVarName?"],
            snippet: "Internal Tcl 9 clock worker. Behaves as catch, then restores errorInfo, errorCode and the error stack as they were before the script ran.",
            source: "Tcl 9 generic/tclClock.c: ClockSafeCatchCmd",
            examples: "::tcl::clock::catch {expr {1/0}} result",
            return_value: "The completion code of the script.",
        },
        Arity::new(1, 3),
        TclType::Int,
        SpecSurface::TCL90_PLUS,
    )
}

fn library_worker_spec(
    name: &'static str,
    hover: HoverSnippet,
    arity: Arity,
    return_type: TclType,
    surface: &'static [SpecSurface],
) -> CommandSpec {
    CommandSpec {
        name,
        hover: Some(hover),
        native_compilation: Some(tcl_registry::native_compilation::NativeCompilationSpec {
            grammar: tcl_registry::native_compilation::NativeCompilationGrammar::NoHook,
            operation: tcl_registry::SemanticOperationId::Invoke,
            body: tcl_registry::native_compilation::NativeBodyCompilation::Inherit,
        }),
        runtime_backing: RuntimeBacking::shipped(name),
        surface: Some(surface),
        arity,
        return_type: Some(return_type),
        ..CommandSpec::DEFAULT
    }
}

pub fn convert_local_to_utc_spec() -> CommandSpec {
    library_worker_spec(
        "tcl::clock::ConvertLocalToUTC",
        HoverSnippet {
            summary: "Convert local seconds to UTC for Tcl's clock library.",
            synopsis: &["tcl::clock::ConvertLocalToUTC dict timezone changeover"],
            snippet: "Internal Tcl clock worker. Reads the dictionary's localSeconds, converts it using the time zone data and returns the dictionary with seconds set.",
            source: "Tcl generic/tclClock.c: ClockConvertlocaltoutcObjCmd",
            examples: "info commands ::tcl::clock::*",
            return_value: "The dictionary with its seconds entry set.",
        },
        Arity::exact(3),
        TclType::Dict,
        SpecSurface::TCL90_PLUS,
    )
}

pub fn convert_local_to_utc_legacy_spec() -> CommandSpec {
    CommandSpec {
        hover: Some(HoverSnippet {
            synopsis: &["tcl::clock::ConvertLocalToUTC dict tzdata changeover"],
            ..convert_local_to_utc_spec()
                .hover
                .expect("clock worker hover")
        }),
        surface: Some(SpecSurface::TCL85_86),
        ..convert_local_to_utc_spec()
    }
}

pub fn julian_day_from_era_year_month_day_spec() -> CommandSpec {
    library_worker_spec(
        "tcl::clock::GetJulianDayFromEraYearMonthDay",
        HoverSnippet {
            summary: "Compute a Julian day from era, year, month and day for Tcl's clock library.",
            synopsis: &["tcl::clock::GetJulianDayFromEraYearMonthDay dict changeover"],
            snippet: "Internal Tcl clock worker. Reads the dictionary's era, year, month and dayOfMonth, and returns the dictionary with julianDay set under the given Gregorian changeover.",
            source: "Tcl generic/tclClock.c: ClockGetjuliandayfromerayearmonthdayObjCmd",
            examples: "info commands ::tcl::clock::*",
            return_value: "The dictionary with its julianDay entry set.",
        },
        Arity::exact(2),
        TclType::Dict,
        SpecSurface::TCL85_PLUS,
    )
}

pub fn julian_day_from_era_year_week_day_spec() -> CommandSpec {
    library_worker_spec(
        "tcl::clock::GetJulianDayFromEraYearWeekDay",
        HoverSnippet {
            summary: "Compute a Julian day from an ISO 8601 week date for Tcl's clock library.",
            synopsis: &["tcl::clock::GetJulianDayFromEraYearWeekDay dict changeover"],
            snippet: "Internal Tcl clock worker. Reads the dictionary's era, iso8601Year, iso8601Week and dayOfWeek, and returns the dictionary with julianDay set under the given Gregorian changeover.",
            source: "Tcl generic/tclClock.c: ClockGetjuliandayfromerayearweekdayObjCmd",
            examples: "info commands ::tcl::clock::*",
            return_value: "The dictionary with its julianDay entry set.",
        },
        Arity::exact(2),
        TclType::Dict,
        SpecSurface::TCL85_PLUS,
    )
}

pub fn oldscan_spec() -> CommandSpec {
    library_worker_spec(
        "tcl::clock::Oldscan",
        HoverSnippet {
            summary: "Parse a free-form date for Tcl's clock library.",
            synopsis: &["tcl::clock::Oldscan stringToParse baseYear baseMonth baseDay"],
            snippet: "Internal Tcl 8.5 and 8.6 clock worker. Parses a free-form date and time with the pre-8.5 yacc grammar, behind clock scan without -format.",
            source: "Tcl 8.5/8.6 generic/tclClock.c: TclClockOldscanObjCmd",
            examples: "info commands ::tcl::clock::*",
            return_value: "A list of the parsed date, time and relative fields.",
        },
        Arity::exact(4),
        TclType::List,
        SpecSurface::TCL85_86,
    )
}

#[cfg(test)]
mod tests {
    use super::TclVersion;

    #[test]
    fn clock_library_worker_surfaces_and_format_argument_pairs() {
        crate::install_test_surface();
        let registry = tcl_registry::CommandRegistry::build_default();
        for version in TclVersion::ALL {
            let dialect = tcl_native_model::InvocationDialect::for_version(version);
            for name in [
                "tcl::clock::ConvertLocalToUTC",
                "tcl::clock::GetJulianDayFromEraYearMonthDay",
                "tcl::clock::GetJulianDayFromEraYearWeekDay",
            ] {
                let spec = registry.get_for_surface(name, dialect.authoring_query());
                assert_eq!(
                    spec.is_some(),
                    version >= TclVersion::V8_5,
                    "{name} {version:?}"
                );
            }
            if version >= TclVersion::V8_5 {
                let spec = registry
                    .get_for_surface("tcl::clock::ConvertLocalToUTC", dialect.authoring_query())
                    .expect("clock worker on Tcl 8.5 and later");
                let expected = if version >= TclVersion::V9_0 {
                    "tcl::clock::ConvertLocalToUTC dict timezone changeover"
                } else {
                    "tcl::clock::ConvertLocalToUTC dict tzdata changeover"
                };
                assert_eq!(spec.hover.expect("clock worker hover").synopsis, [expected]);
            }
        }
        let arity = super::parse_format_args_spec().arity;
        for count in 0..8 {
            assert_eq!(arity.accepts(count), count % 2 == 1, "{count}");
        }
    }

    fn c8_library(version: TclVersion) -> bool {
        matches!(version, TclVersion::V8_5 | TclVersion::V8_6)
    }

    #[test]
    fn every_registered_library_worker_has_a_registry_spec_on_its_releases() {
        crate::install_test_surface();
        let registry = tcl_registry::CommandRegistry::build_default();
        for version in TclVersion::ALL {
            let dialect = tcl_native_model::InvocationDialect::for_version(version);
            let workers = dialect.clock_library_workers();
            assert_eq!(workers.len(), if c8_library(version) { 7 } else { 0 });
            for worker in workers {
                let name = worker.trim_start_matches("::");
                assert!(
                    registry
                        .get_for_surface(name, dialect.authoring_query())
                        .is_some(),
                    "{name} on {version:?}"
                );
                assert_eq!(
                    registry
                        .native_compilation_for_registration(name, dialect)
                        .map(|recipe| recipe.compiler_hook_presence(dialect)),
                    Some(Some(false)),
                    "{name} on {version:?}"
                );
            }
        }
    }
    #[test]
    fn private_date_worker_is_a_shipped_dict_with_a_null_hook_from_8_5() {
        crate::install_test_surface();
        let registry = tcl_registry::CommandRegistry::build_default();
        for version in TclVersion::ALL {
            let dialect = tcl_native_model::InvocationDialect::for_version(version);
            let selected = version >= TclVersion::V8_5;
            assert_eq!(
                dialect.clock_get_date_fields_registration().is_some(),
                c8_library(version)
            );
            let spec =
                registry.get_for_surface("tcl::clock::GetDateFields", dialect.authoring_query());
            assert_eq!(spec.is_some(), selected);
            let compilation =
                registry.native_compilation_for_registration("tcl::clock::GetDateFields", dialect);
            assert_eq!(
                compilation.map(|recipe| recipe.compiler_hook_presence(dialect)),
                selected.then_some(Some(false))
            );
        }
        assert_eq!(
            tcl_registry::purity::PurityDomains::of_command(&super::get_date_fields_spec())
                .pure_releases(tcl_dialect::model::Family::Tcl),
            [] as [&str; 0]
        );
        assert_eq!(
            super::get_date_fields_spec().return_type,
            Some(super::TclType::Dict)
        );
    }

    #[test]
    fn private_environment_worker_has_the_measured_surface_and_null_hook_from_8_5() {
        crate::install_test_surface();
        let registry = tcl_registry::CommandRegistry::build_default();
        for version in TclVersion::ALL {
            let dialect = tcl_native_model::InvocationDialect::for_version(version);
            let compiler =
                registry.native_compilation_for_registration("tcl::clock::getenv", dialect);
            assert_eq!(
                dialect.clock_getenv_registration().is_some(),
                c8_library(version)
            );
            assert_eq!(compiler.is_some(), version >= TclVersion::V8_5);
            if let Some(compiler) = compiler {
                assert_eq!(compiler.compiler_hook_presence(dialect), Some(false));
            }
        }
        assert_eq!(
            tcl_registry::purity::PurityDomains::of_command(&super::getenv_spec())
                .pure_releases(tcl_dialect::model::Family::Tcl),
            [] as [&str; 0]
        );
    }
    #[test]
    fn private_format_worker_has_only_the_measured_c8_library_surface_and_null_hook() {
        crate::install_test_surface();
        let registry = tcl_registry::CommandRegistry::build_default();
        for version in TclVersion::ALL {
            let dialect = tcl_native_model::InvocationDialect::for_version(version);
            let registration = dialect.clock_parse_format_args_registration();
            let compiler = registry
                .native_compilation_for_registration("tcl::clock::ParseFormatArgs", dialect);
            assert_eq!(registration.is_some(), c8_library(version));
            assert_eq!(compiler.is_some(), c8_library(version));
            if let Some(compiler) = compiler {
                assert_eq!(compiler.compiler_hook_presence(dialect), Some(false));
            }
        }
        let spec = super::parse_format_args_spec();
        assert_eq!(
            tcl_registry::purity::PurityDomains::of_command(&spec)
                .pure_releases(tcl_dialect::model::Family::Tcl),
            [] as [&str; 0]
        );
    }

    #[test]
    fn clock_bootstrap_and_compiler_registration_keep_independent_evidence() {
        use tcl_dialect::TclVersion;
        use tcl_native_model::InvocationDialect;
        crate::install_test_surface();

        let registry = tcl_registry::CommandRegistry::build_default();
        let dialect = InvocationDialect::for_version(TclVersion::V8_6);
        for member in ["clicks", "seconds", "milliseconds", "microseconds"] {
            let identity = format!("tcl::clock::{member}");
            let compiler = registry
                .native_compilation_for_registration(&identity, dialect)
                .unwrap();
            assert_eq!(compiler.compiler_hook_presence(dialect), Some(true));
            assert_eq!(
                compiler.operation,
                tcl_registry::SemanticOperationId::Invoke
            );
            assert_eq!(
                compiler.body,
                tcl_registry::native_compilation::NativeBodyCompilation::Inherit
            );
            assert!(
                registry
                    .native_compilation_for_registration(
                        &identity,
                        InvocationDialect::for_version(TclVersion::V8_5)
                    )
                    .is_none()
            );
        }
        for member in ["add", "format", "scan"] {
            let compiler = registry
                .native_compilation_for_registration(&format!("tcl::clock::{member}"), dialect)
                .unwrap();
            assert_eq!(compiler.compiler_hook_presence(dialect), Some(false));
        }
        assert!(
            registry
                .native_compilation_for_registration("tcl::clock::unmeasured", dialect)
                .is_none()
        );
        for version in [TclVersion::V9_0, TclVersion::V9_1] {
            let dialect = InvocationDialect::for_version(version);
            for member in ["add", "format", "scan"] {
                let compiler = registry
                    .native_compilation_for_registration(&format!("tcl::clock::{member}"), dialect)
                    .unwrap();
                assert_eq!(compiler.compiler_hook_presence(dialect), Some(true));
            }
        }
        for version in TclVersion::ALL {
            assert_eq!(
                InvocationDialect::for_version(version)
                    .clock_bootstrap_ensemble()
                    .is_some(),
                matches!(
                    version,
                    TclVersion::V8_6 | TclVersion::V9_0 | TclVersion::V9_1
                )
            );
            assert_eq!(
                InvocationDialect::for_version(version)
                    .clock_complete_stock_ensemble_members()
                    .is_some(),
                matches!(version, TclVersion::V9_0 | TclVersion::V9_1)
            );
        }
        assert_eq!(
            InvocationDialect::for_version(TclVersion::V9_0)
                .clock_complete_stock_ensemble_members(),
            Some(
                [
                    "add",
                    "clicks",
                    "format",
                    "microseconds",
                    "milliseconds",
                    "scan",
                    "seconds"
                ]
                .as_slice()
            )
        );
        let unknown = InvocationDialect {
            native_family: None,
            core_point: None,
            tcl_version: None,
            ..dialect
        };
        assert!(unknown.clock_bootstrap_ensemble().is_none());
        assert!(
            registry
                .native_compilation_for_registration("tcl::clock::seconds", unknown)
                .is_none()
        );
    }
}
