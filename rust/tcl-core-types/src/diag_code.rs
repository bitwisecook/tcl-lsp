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

//! Stable diagnostic-code identities and their published metadata.
//!
//! Every diagnostic the analyser, compiler-checks pipeline, CLI, and LSP emit is
//! tagged with one of these codes (`W210`, `E001`, `O100`, `IRULE3102`, …).
//! Rather than a bare string literal at each site, [`DiagCode`] makes the
//! set a single typed vocabulary so a code cannot be mistyped, an unknown
//! code is a parse error at the one boundary that ingests user config, and the
//! full catalogue is enumerable ([`DiagCode::ALL`]).
//!
//! Each variant also carries its *documentation metadata* — the section/category,
//! one-line description, and default-on flag that the published code tables
//! (`docs/generated/diagnostic_tables.md` and friends) are generated from. This
//! module is therefore the single source of truth for both the code identities
//! and the docs: `cargo xtask diag-tables` renders the tables from
//! [`DiagCode::ALL`], and a check-mode guard fails the build if the committed
//! tables ever drift from what the enum would produce.
//!
//! The string spelling is the wire/UI contract (LSP `Diagnostic.code`, CLI
//! output, `--disable W123`, the docs); [`DiagCode::as_str`] / [`core::fmt::Display`]
//! produce it and [`core::str::FromStr`] parses it back.

use core::fmt;
use core::str::FromStr;

/// The coarse family a [`DiagCode`] belongs to, derived from its letter prefix.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum DiagFamily {
    /// `E###` — hard errors (parse / arity).
    Error,
    /// `W###` — lint warnings.
    Warning,
    /// `I###` — informational notes.
    Info,
    /// `S###` — shimmer (representation-change) notes.
    Shimmer,
    /// `T###` — taint / injection findings.
    Taint,
    /// `O###` — optimiser rewrites and constant-fold notes.
    Optimisation,
    /// `IRULE####` — iRules-dialect flow checks.
    IRule,
}

/// The documentation *section* a diagnostic belongs to — a finer grouping than
/// [`DiagFamily`] (e.g. `W###` codes split across `Warning`, `Variable`,
/// `Security`, `Hint`, `Tclpkg`). Declaration order is the order sections appear
/// in the generated tables.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum DiagSection {
    /// Hard parse / arity errors.
    Error,
    /// Style & best-practice lints.
    Warning,
    /// Variable usage lints.
    Variable,
    /// Security / injection lints.
    Security,
    /// Non-actionable hints.
    Hint,
    /// Shimmer (representation-change) notes.
    Shimmer,
    /// Taint / injection findings.
    Taint,
    /// Tk-toolkit lints.
    Tk,
    /// iRules-dialect flow checks.
    Irules,
    /// iRules security findings.
    IrulesSecurity,
    /// iRules variable-scoping checks.
    IrulesVariable,
    /// BIG-IP configuration-model checks.
    Bigip,
    /// F5 Distributed Cloud (XC) translatability findings.
    Xc,
    /// `SslicTcl` declarative TLS-document checks.
    Sslic,
    /// `tclpkg` package-manager diagnostics.
    Tclpkg,
}

impl DiagSection {
    /// The lower-case section key used in the generated tables.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Error => "error",
            Self::Warning => "warning",
            Self::Variable => "variable",
            Self::Security => "security",
            Self::Hint => "hint",
            Self::Shimmer => "shimmer",
            Self::Taint => "taint",
            Self::Tk => "tk",
            Self::Irules => "irules",
            Self::IrulesSecurity => "irules_security",
            Self::IrulesVariable => "irules_variable",
            Self::Bigip => "bigip",
            Self::Xc => "xc",
            Self::Sslic => "sslictcl",
            Self::Tclpkg => "tclpkg",
        }
    }
}

/// An optimisation-pass category. A profile enables a set of categories; the
/// generated `readability`/`standard`/`full` columns and the runtime
/// `profile_to_disabled` gate both key off this (see
/// `tcl_optimiser::profiles`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum OptCategory {
    /// Idiomatic rewrites, no code removal/restructuring.
    Readability,
    /// Constant folding and propagation.
    ConstantFolding,
    /// Pattern-recognition rewrites.
    Pattern,
    /// Dead-code / dead-store elimination.
    Dce,
    /// Code motion (hoisting / sinking).
    CodeMotion,
    /// Tail-call / recursion transforms.
    Recursion,
}

impl OptCategory {
    /// The lower-case category key used in the generated tables.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Readability => "readability",
            Self::ConstantFolding => "constant_folding",
            Self::Pattern => "pattern",
            Self::Dce => "dce",
            Self::CodeMotion => "code_motion",
            Self::Recursion => "recursion",
        }
    }

    /// Whether the `readability` profile enables this category (it only enables
    /// [`OptCategory::Readability`]).
    #[must_use]
    pub const fn in_readability_profile(self) -> bool {
        matches!(self, Self::Readability)
    }

    /// Whether the `standard` profile enables this category (`readability` +
    /// constant folding + pattern recognition).
    #[must_use]
    pub const fn in_standard_profile(self) -> bool {
        matches!(
            self,
            Self::Readability | Self::ConstantFolding | Self::Pattern
        )
    }
}

/// A presentation *tag* a diagnostic carries in addition to its severity —
/// the LSP `DiagnosticTag` vocabulary (LSP 3.15+).
///
/// A tag says something about the *kind* of finding that the editor renders
/// specially, orthogonally to how loud it is: VS Code fades a range tagged
/// [`DiagTag::Unnecessary`] and strikes through one tagged
/// [`DiagTag::Deprecated`].  That fade is the cue users actually recognise as
/// "this identifier is unused" — a bare `hint` severity on a one-character
/// span renders as three near-invisible dots and is effectively silent.
///
/// **The mapping is table data, not code.**  Which codes carry which tag is
/// declared alongside the code itself in the `diagnostic_codes!` table below
/// (`… , tag: Unnecessary`), and every consumer — the LSP server, the CLI,
/// any future editor bridge — reads it back through [`DiagCode::lsp_tag`].
/// Tagging a newly-added diagnostic is therefore a one-token edit to its row,
/// never a new `match` arm in a consumer.  The same holds for the
/// *deprecated-command* diagnostics: which commands are deprecated is
/// registry data (a lifecycle declaration and its optional typed fix hook
/// drive `W144`, and the iRules registry drives
/// `IRULE1003`/`IRULE2001`/`IRULE2002`), so marking a newly-deprecated
/// command is a spec edit and the strikethrough follows for free.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum DiagTag {
    /// LSP `DiagnosticTag.Unnecessary` (`1`). Unused or unreachable code —
    /// rendered faded/greyed-out. Correct for "you wrote this and nothing
    /// reads it", **not** for "this is wrong": greying out a genuine defect
    /// hides it.
    Unnecessary,
    /// LSP `DiagnosticTag.Deprecated` (`2`). Deprecated or obsolete — rendered
    /// struck through.
    Deprecated,
}

impl DiagTag {
    /// The wire value of the LSP `DiagnosticTag` enum: `1` for
    /// [`Self::Unnecessary`], `2` for [`Self::Deprecated`].
    #[must_use]
    pub const fn lsp_value(self) -> u8 {
        match self {
            Self::Unnecessary => 1,
            Self::Deprecated => 2,
        }
    }
}

/// The published-table metadata for one [`DiagCode`]: either a diagnostic
/// (section + default-on flag) or an optimisation (category). Both carry the
/// one-line description the tables render, and both may carry a presentation
/// [`DiagTag`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DocRow {
    /// A diagnostic row (`E###`/`W###`/`S###`/`T###`/`IRULE###`/…).
    Diagnostic {
        /// The documentation section it groups under.
        section: DiagSection,
        /// Whether the diagnostic is emitted by default (the table's `Default`
        /// column: `✓` when true, `✗` when opt-in).
        default_on: bool,
        /// Whether the code is *internal* — always active and not exposed as a
        /// user-configurable toggle (parse/structure errors, host-config
        /// validators, translation markers). Excluded from the editor-settings
        /// catalogue.
        internal: bool,
        /// Whether the code is *reserved* — specified and documented (a real
        /// section, a real description, a genuine future producer) but no
        /// analyser/compiler-checks path emits it **yet**, because the
        /// subsystem it depends on isn't wired up (e.g. `W130`-`W134` need
        /// `tclpkg.tcl`/`tclpkg.lock` awareness the analyser doesn't have).
        /// Distinct from `internal`: an internal code is *always* active and
        /// deliberately not user-configurable; a reserved code is *never*
        /// active yet and would otherwise offer a setting that visibly does
        /// nothing — so it is excluded from the generated editor-settings
        /// catalogues the same way `internal` is, but for the opposite
        /// reason, and it stays included in [`DiagCode::ALL`] and the
        /// published code tables: it is a real, load-bearing identity, not
        /// dead code.
        reserved: bool,
        /// The one-line description.
        description: &'static str,
        /// The LSP presentation tag this code carries, if any — see
        /// [`DiagTag`] and [`DiagCode::lsp_tag`].
        tag: Option<DiagTag>,
    },
    /// An optimisation row (`O###`).
    Optimisation {
        /// The optimisation category.
        category: OptCategory,
        /// The one-line description.
        description: &'static str,
        /// The LSP presentation tag this code carries, if any — see
        /// [`DiagTag`] and [`DiagCode::lsp_tag`].
        tag: Option<DiagTag>,
    },
}

/// Error returned when a string is not a known [`DiagCode`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UnknownDiagCode;

impl fmt::Display for UnknownDiagCode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("unknown diagnostic code")
    }
}

macro_rules! diagnostic_codes {
    (
        $( $variant:ident => $str:literal, $kind:ident ( $($meta:tt)* ) ; )+
    ) => {
        /// A stable diagnostic-code identity. See the [module docs](self).
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
        pub enum DiagCode {
            $(
                #[doc = concat!("The `", $str, "` diagnostic.")]
                $variant,
            )+
        }

        impl DiagCode {
            /// Every diagnostic code, in declaration order. Lets the doc
            /// generator and a completeness guard iterate the full catalogue.
            pub const ALL: &'static [DiagCode] = &[ $(DiagCode::$variant),+ ];

            /// The stable wire/UI spelling (e.g. `"W210"`).
            #[must_use]
            pub const fn as_str(self) -> &'static str {
                match self { $(DiagCode::$variant => $str,)+ }
            }

            /// The published-table metadata for this code (section/category,
            /// description, default-on flag). The single source the generated
            /// code tables are rendered from.
            #[must_use]
            pub const fn doc_row(self) -> DocRow {
                match self { $(DiagCode::$variant => diagnostic_codes!(@row $kind ( $($meta)* )),)+ }
            }

            /// Whether this is an *internal* diagnostic — always active and not
            /// exposed as a user-configurable toggle. Optimisations are never
            /// internal. Drives the editor-settings catalogue's exclusion set.
            #[must_use]
            pub const fn is_internal(self) -> bool {
                matches!(
                    self.doc_row(),
                    DocRow::Diagnostic { internal: true, .. }
                )
            }

            /// Whether this code is *reserved* — specified and documented
            /// but not emitted by any analyser/compiler-checks path yet
            /// (see [`DocRow::Diagnostic::reserved`]). Excluded from the
            /// generated editor-settings catalogues the same way
            /// [`Self::is_internal`] is; still a full member of
            /// [`Self::ALL`] and the published code tables.
            #[must_use]
            pub const fn is_reserved(self) -> bool {
                matches!(
                    self.doc_row(),
                    DocRow::Diagnostic { reserved: true, .. }
                )
            }
        }

        impl FromStr for DiagCode {
            type Err = UnknownDiagCode;
            fn from_str(s: &str) -> Result<Self, Self::Err> {
                match s {
                    $($str => Ok(DiagCode::$variant),)+
                    _ => Err(UnknownDiagCode),
                }
            }
        }
    };

    // The `, tag: <Variant>` suffix is optional on every row form: a row
    // without it carries no LSP presentation tag. Keeping it a trailing
    // suffix (rather than a new positional field) is what makes the whole
    // table's existing ~250 rows unchanged by the addition of tags.
    (@row diag ( $sec:ident, $default:literal, $desc:literal $(, tag: $tag:ident)? )) => {
        DocRow::Diagnostic {
            section: DiagSection::$sec,
            default_on: $default,
            internal: false,
            reserved: false,
            description: $desc,
            tag: diagnostic_codes!(@tag $($tag)?),
        }
    };
    (@row diag_internal ( $sec:ident, $default:literal, $desc:literal $(, tag: $tag:ident)? )) => {
        DocRow::Diagnostic {
            section: DiagSection::$sec,
            default_on: $default,
            internal: true,
            reserved: false,
            description: $desc,
            tag: diagnostic_codes!(@tag $($tag)?),
        }
    };
    (@row diag_reserved ( $sec:ident, $default:literal, $desc:literal $(, tag: $tag:ident)? )) => {
        DocRow::Diagnostic {
            section: DiagSection::$sec,
            default_on: $default,
            internal: false,
            reserved: true,
            description: $desc,
            tag: diagnostic_codes!(@tag $($tag)?),
        }
    };
    (@row opt ( $cat:ident, $desc:literal $(, tag: $tag:ident)? )) => {
        DocRow::Optimisation {
            category: OptCategory::$cat,
            description: $desc,
            tag: diagnostic_codes!(@tag $($tag)?),
        }
    };

    (@tag) => { None };
    (@tag $tag:ident) => { Some(DiagTag::$tag) };
}

diagnostic_codes! {
    E001 => "E001", diag(Error, true, "Missing dispatch word — e.g. bare `string` without a subcommand, or `$obj` with no TclOO method.");
    E002 => "E002", diag(Error, true, "Too few arguments for command.");
    E003 => "E003", diag(Error, true, "Too many arguments for command.");
    E004 => "E004", diag_internal(Error, true, "Malformed `if` command — missing clauses or extra words after `else`.");
    E005 => "E005", diag(Error, true, "Wrong argument-count shape for command — an in-range count that doesn't fit the command's key/value-pair or paired-argument pattern (e.g. an odd `dict create` tail, an unpaired `foreach` list, or a `switch` count matching neither its shorthand nor its pattern/body-pair form).");
    E006 => "E006", diag(Error, true, "Invalid literal formal-parameter list — Tcl cannot create the procedure or method.");
    E007 => "E007", diag(Error, true, "The selected Tcl variable is constant and cannot be written.");
    E100 => "E100", diag_internal(Error, true, "Unmatched `]` — missing opening `[`?");
    E101 => "E101", diag_internal(Error, true, "Missing `{` after `switch` — case bodies follow without braces.");
    E102 => "E102", diag_internal(Error, true, "Unmatched `}` — missing opening `{`?");
    E103 => "E103", diag_internal(Error, true, "Missing `}` — a nested body consumed this closing brace.");
    E200 => "E200", diag(Error, true, "Unterminated command — the parser could not tell where it ends (missing `]` / `\"` / `}`).");
    E201 => "E201", diag_internal(Error, true, "Unterminated command substitution — missing close bracket `]`.");
    E202 => "E202", diag_internal(Error, true, "Unterminated double-quoted string — missing closing `\"`.");
    E203 => "E203", diag_internal(Error, true, "Unterminated braced word — missing closing `}`.");
    E204 => "E204", diag_internal(Error, true, "Extra characters after the close brace of a `${name}` variable reference.");
    E205 => "E205", diag_internal(Error, true, "Extra characters after the close quote in a variable name.");
    E206 => "E206", diag_internal(Error, true, "Missing close brace for a `${name}` variable reference.");
    E207 => "E207", diag_internal(Error, true, "Nesting depth exceeds the analysis limit — diagnostics past this point are not collected (matches Tcl's own `interp recursionlimit` error, but reported as a diagnostic rather than a runtime error).");
    E208 => "E208", diag(Error, true, "Invalid literal regular expression.");
    E209 => "E209", diag(Error, true, "Malformed literal iRules expression.");
    H300 => "H300", diag(Hint, true, "Possible paste error — repeated assignment to same variable with same value.");
    H301 => "H301", diag(Hint, true, "Command used above the `package require` that provides it — the file reads top-down as if the package were not yet loaded, though Tcl only resolves the name when the call runs.");
    I230 => "I230", diag(Hint, true, "Constant branch condition — the alternate branch is provably unreachable.");
    I231 => "I231", diag(Hint, true, "Constant switch arm condition — the arm is provably unreachable.");
    Irule1001 => "IRULE1001", diag(Irules, true, "Command invalid or ineffective in this iRules event.");
    Irule1002 => "IRULE1002", diag(Irules, true, "Unknown iRules event name.");
    Irule1003 => "IRULE1003", diag(Irules, true, "Deprecated iRules event.", tag: Deprecated);
    Irule1004 => "IRULE1004", diag(Irules, true, "Explicit event priority required by the registry policy.");
    Irule1005 => "IRULE1005", diag(Irules, true, "Data event without its required registered collection operation.");
    Irule1006 => "IRULE1006", diag(Irules, true, "Payload access without its required registered collection operation.");
    Irule1007 => "IRULE1007", diag(Irules, true, "Collection without its required registered release operation on the same connection side.");
    Irule1008 => "IRULE1008", diag(Irules, true, "`*::release` without a matching `*::collect` on the same connection side.");
    Irule1009 => "IRULE1009", diag(Irules, true, "iRules event priority is outside the allowed range.");
    Irule1201 => "IRULE1201", diag(Irules, true, "HTTP command used after `HTTP::respond`/`HTTP::redirect`.");
    Irule1202 => "IRULE1202", diag(Irules, true, "Multiple `HTTP::respond`/`HTTP::redirect` on different branches.");
    Irule2001 => "IRULE2001", diag(Irules, true, "Deprecated `matchclass` — use `class match` instead.", tag: Deprecated);
    Irule2002 => "IRULE2002", diag(Irules, true, "Deprecated iRules command.", tag: Deprecated);
    Irule2003 => "IRULE2003", diag(Irules, true, "Unsafe iRules command.");
    Irule2004 => "IRULE2004", diag(Irules, true, "Command refused by the iRules rule compiler at load — present in TMM's interpreter and reachable via `eval` at runtime.");
    Irule2005 => "IRULE2005", diag(IrulesSecurity, true, "iRules command form covered by an F5 security advisory.");
    Irule2101 => "IRULE2101", diag(Irules, true, "Regular-expression performance or simplification in a high-frequency event.");
    Irule2102 => "IRULE2102", diag(Irules, false, "Separate iRules switch pattern and body arguments.");
    Irule2201 => "IRULE2201", diag(Irules, true, "iRule source exceeds the BIG-IP size limit.");
    Irule3001 => "IRULE3001", diag(IrulesSecurity, true, "Tainted data in HTTP response body.");
    Irule3002 => "IRULE3002", diag(IrulesSecurity, true, "Tainted data in HTTP header or cookie value.");
    Irule3003 => "IRULE3003", diag(IrulesSecurity, true, "Tainted data in `log` command — log injection risk.");
    Irule3004 => "IRULE3004", diag(IrulesSecurity, true, "Tainted data in an `HTTP::redirect` URL — open-redirect risk.");
    Irule3101 => "IRULE3101", diag(IrulesSecurity, true, "`HTTP::uri`/`HTTP::path` set to value not provably starting with `/`.");
    Irule3102 => "IRULE3102", diag(IrulesSecurity, true, "`HTTP::path`/`HTTP::uri`/`HTTP::query` getter used without `-normalized`.");
    Irule3103 => "IRULE3103", diag_internal(IrulesSecurity, true, "Manual split/match of an un-normalised URI getter — parse-differential / traversal risk.");
    Bigip6001 => "BIGIP6001", diag(Bigip, true, "iRule references a data group not found in the configuration.");
    Bigip6002 => "BIGIP6002", diag(Bigip, true, "iRule references a pool not found in the configuration.");
    Bigip6003 => "BIGIP6003", diag(Bigip, true, "Virtual server references an iRule that is not defined in the configuration.");
    Bigip6004 => "BIGIP6004", diag(Bigip, true, "An attached iRule uses HTTP:: or SSL:: commands without the matching virtual-server profile.");
    Bigip6005 => "BIGIP6005", diag(Bigip, true, "Virtual server references a pool that is not defined in the configuration.");
    Bigip6006 => "BIGIP6006", diag(Bigip, true, "Data group is defined but not referenced by any iRule in the configuration.");
    Bigip6007 => "BIGIP6007", diag(Bigip, true, "iRule references an SNAT pool not found in the configuration.");
    Bigip6008 => "BIGIP6008", diag(Bigip, true, "Pool has no members defined.");
    Bigip6009 => "BIGIP6009", diag(Bigip, true, "Virtual server has a duplicate iRule attachment.");
    Bigip6010 => "BIGIP6010", diag(Bigip, true, "An attached iRule uses a persistence profile that is not attached to the virtual server.");
    Bigip6011 => "BIGIP6011", diag(Bigip, true, "IP-type data group contains an invalid IP address or network record.");
    Bigip6012 => "BIGIP6012", diag(Bigip, true, "Attached iRules handle the same event at the same effective priority.");
    Bigip6013 => "BIGIP6013", diag(Bigip, true, "A registry-declared BIG-IP object reference could not be resolved.");
    Bigip6014 => "BIGIP6014", diag(Bigip, true, "A BIG-IP object declaration duplicates another object of the same kind and path.");
    Bigip6015 => "BIGIP6015", diag(Bigip, true, "A literal address is invalid for its BIG-IP configuration or iRules grammar.");
    Bigip6038 => "BIGIP6038", diag(Bigip, true, "An iRule event requires a profile that is not active on its virtual server.");
    Bigip6039 => "BIGIP6039", diag(Bigip, true, "A virtual server attaches incompatible profile types.");
    Bigip6040 => "BIGIP6040", diag(Bigip, true, "An HTTP request read can follow response commitment in an earlier handler.");
    Bigip6041 => "BIGIP6041", diag(Bigip, true, "An HTTP URI or header value read in a timer callback requires a cached HTTP header.");
    Bigip6042 => "BIGIP6042", diag(Bigip, true, "An HTTP request collector can lower an earlier pending collection and raise ERR_ARG.");
    Bigip6043 => "BIGIP6043", diag(Bigip, true, "An iRule data-group prefix search can return different values depending on record order.");
    Bigip6044 => "BIGIP6044", diag(Bigip, true, "HTTP retry can re-enter a response handler without an in-rule limit.");
    Bigip6045 => "BIGIP6045", diag(Bigip, true, "An iRule exact search materializes all names of a data group.");
    Bigip6046 => "BIGIP6046", diag(Bigip, true, "A bare load-balancer reselection can choose the same pinned member after a failure.");
    Bigip6047 => "BIGIP6047", diag(Bigip, true, "A member read in LB_FAILED observes the failed member before queued reselection takes effect.");
    Iapp7001 => "IAPP7001", diag(Bigip, true, "iApp implementation references a presentation field that is not defined.");
    Iapp7002 => "IAPP7002", diag(Bigip, true, "iApp presentation field is never referenced by the implementation.");
    Iapp7003 => "IAPP7003", diag(Bigip, true, "iApp presentation `#include` file could not be resolved.");
    // The `XC###` family is the iRule -> F5 Distributed Cloud translatability
    // report (`f5-xc`), surfaced inline by the LSP.  `XC1##` are translated
    // constructs (published at hint severity), `XC2##` partial ones and
    // `XC3##` untranslatable ones (both informational) — the severity rule
    // lives with the producer in `f5_xc::diagnostics`.  They are ordinary
    // user-configurable codes: the server already honours
    // `tclLsp.diagnostics.<CODE> = false` for them.  `XC104` and `XC202` are
    // deliberately absent — no producer has ever emitted them.
    Xc100 => "XC100", diag(Xc, true, "iRule construct translates to an XC configuration object.");
    Xc101 => "XC101", diag(Xc, true, "iRule construct translates to an XC L7 route.");
    Xc102 => "XC102", diag(Xc, true, "iRule construct translates to an XC service policy rule.");
    Xc103 => "XC103", diag(Xc, true, "iRule construct translates to an XC header action.");
    Xc105 => "XC105", diag(Xc, true, "iRule data-group match translates to an XC service policy rule — each data-group entry may need a rule of its own.");
    Xc106 => "XC106", diag(Xc, true, "iRule construct translates to an XC WAF exclusion rule.");
    Xc107 => "XC107", diag(Xc, true, "No XC action needed — the iRule construct is already XC's default behaviour.");
    Xc200 => "XC200", diag(Xc, true, "Construct is only partially translatable — the match criteria cannot be determined statically.");
    Xc201 => "XC201", diag(Xc, true, "iRules event has no XC equivalent — the whole event handler is untranslatable.");
    Xc203 => "XC203", diag(Xc, true, "Conditional logic is only partially translatable — review the XC match criteria manually.");
    Xc250 => "XC250", diag(Xc, true, "iRules event maps to a separate XC feature rather than to this configuration.");
    Xc300 => "XC300", diag(Xc, true, "Dynamic or procedural construct has no XC equivalent — consider App Stack for this logic.");
    Xc301 => "XC301", diag(Xc, true, "L4/protocol-specific command has no XC equivalent — consider App Stack for this logic.");
    Sslic1001 => "SSLIC1001", diag(Sslic, true, "SslicTcl declaration is not valid Tcl syntax or has an unclosed delimiter.");
    Sslic1002 => "SSLIC1002", diag(Sslic, true, "SslicTcl declaration uses substitution or argument expansion; the vocabulary is declarative.");
    Sslic1003 => "SSLIC1003", diag(Sslic, true, "SslicTcl document is missing its `sslictcl VERSION` header.");
    Sslic1004 => "SSLIC1004", diag(Sslic, true, "SslicTcl document declares its `sslictcl` header more than once.");
    Sslic1005 => "SSLIC1005", diag(Sslic, true, "SslicTcl declaration has the wrong number of words.");
    Sslic1006 => "SSLIC1006", diag(Sslic, true, "SslicTcl declaration body must be a braced literal.");
    Sslic1007 => "SSLIC1007", diag(Sslic, true, "SslicTcl closed block contains an unknown member.");
    Sslic1008 => "SSLIC1008", diag(Sslic, true, "SslicTcl declaration duplicates an earlier declaration of the same kind and name.");
    Sslic1009 => "SSLIC1009", diag(Sslic, true, "SslicTcl value is outside its declared domain.");
    Sslic1010 => "SSLIC1010", diag(Sslic, true, "SslicTcl declaration is missing a required member.");
    Sslic1011 => "SSLIC1011", diag(Sslic, true, "SslicTcl declaration references a name that is not declared.");
    Sslic1012 => "SSLIC1012", diag(Sslic, true, "SslicTcl declaration combines mutually exclusive members.");
    Sslic1101 => "SSLIC1101", diag(Sslic, true, "SslicTcl unknown declaration preserved as an extension.");
    Sslic1102 => "SSLIC1102", diag(Sslic, true, "SslicTcl document vocabulary is newer than this build supports; unknown declarations are preserved.");
    Sslic1103 => "SSLIC1103", diag(Sslic, true, "SslicTcl `predicate` body is retained but never evaluated in vocabulary 1.");
    Irule4001 => "IRULE4001", diag(IrulesVariable, true, "Write to `static::` variable outside `RULE_INIT`.");
    Irule4002 => "IRULE4002", diag(IrulesVariable, true, "Generic `static::` variable name — collision likely across iRules.");
    Irule4003 => "IRULE4003", diag(IrulesVariable, true, "Variable scoping concern across events.");
    Irule4004 => "IRULE4004", diag(IrulesVariable, true, "Constant `set` in per-request event could be hoisted to an earlier once-per-connection event.");
    Irule4005 => "IRULE4005", diag(IrulesVariable, true, "Potential race — `static::` variable written outside `RULE_INIT` and read in another event.");
    Irule4006 => "IRULE4006", diag(IrulesVariable, true, "Per-request handler decodes the same value twice.");
    Irule5001 => "IRULE5001", diag(Irules, true, "Ungated `log` in a high-frequency event.");
    Irule5002 => "IRULE5002", diag(Irules, true, "`drop`/`reject`/`discard` without `event disable all` or `return`.");
    Irule5003 => "IRULE5003", diag_internal(Irules, true, "Loop condition `$x != 0` can skip zero when decremented past it — use `$x > 0`.");
    Irule5004 => "IRULE5004", diag(Irules, true, "`DNS::return` without `return`.");
    Irule5005 => "IRULE5005", diag(Irules, true, "Direct proc invocation without `call` — use `call proc_name`.");
    Irule5006 => "IRULE5006", diag(Irules, true, "Top-level-only command used inside a nested body.");
    Irule5007 => "IRULE5007", diag(Irules, true, "Executable command used on iRules' declaration-only top level.");
    Irule6001 => "IRULE6001", diag_internal(Irules, true, "`global`/`::`-qualified variable forces CMP compatibility mode, pinning the virtual server to one TMM — use `static::`.");
    O100 => "O100", opt(ConstantFolding, "Propagate constant variables into expressions and command arguments.");
    O101 => "O101", opt(ConstantFolding, "Fold constant integer expressions.");
    O102 => "O102", opt(ConstantFolding, "Forward a variable's single reaching literal load to its use sites.");
    O103 => "O103", opt(ConstantFolding, "Fold static procedure calls using interprocedural summaries.");
    O104 => "O104", opt(Pattern, "Fold static string build chains into a single assignment.");
    O105 => "O105", opt(ConstantFolding, "Propagate constants into variable references and detect redundant computations (GVN/CSE).");
    O106 => "O106", opt(CodeMotion, "Hoist loop-invariant computations.");
    O107 => "O107", opt(Dce, "Eliminate unreachable dead code.");
    O108 => "O108", opt(Dce, "Eliminate transitively dead code.");
    O109 => "O109", opt(Dce, "Eliminate dead stores.");
    O110 => "O110", opt(ConstantFolding, "Canonicalise expressions (InstCombine).");
    O111 => "O111", opt(Readability, "Brace expression performance hints (paired with W100).");
    O112 => "O112", opt(Dce, "Eliminate constant-condition compound statements.");
    O113 => "O113", opt(ConstantFolding, "Strength-reduce expressions (`x**2` → `x*x`, `x%8` → `x&7`).");
    O114 => "O114", opt(Readability, "Recognise `incr` idiom (`set x [expr {$x + N}]` → `incr x N`).");
    O115 => "O115", opt(Readability, "Remove redundant nested `[expr {...}]` in expression context.");
    O116 => "O116", opt(ConstantFolding, "Fold constant `[list a b c]` to literal value.");
    O117 => "O117", opt(Readability, "Simplify `[string length $s] == 0` → `$s eq \"\"`.");
    O118 => "O118", opt(ConstantFolding, "Fold constant `[lindex {a b c} 1]` to element.");
    O119 => "O119", opt(Pattern, "Pack consecutive `set` literals into `lassign`/`foreach`.");
    O120 => "O120", opt(Readability, "Prefer `eq`/`ne` over `==`/`!=` for string comparisons.");
    O121 => "O121", opt(Recursion, "Rewrite self-recursive tail calls to `tailcall`.");
    O122 => "O122", opt(Recursion, "Convert fully tail-recursive proc to iterative `while` loop.");
    O123 => "O123", opt(Recursion, "Detect non-tail recursion eligible for accumulator introduction (hint only).");
    O124 => "O124", opt(Dce, "Comment out unused procs in iRules (not called from any event).");
    O125 => "O125", opt(CodeMotion, "Sink side-effect-free assignments into the deepest decision block (`if`/`switch`) that uses them.");
    O126 => "O126", opt(Dce, "Remove unused variable assignments — eliminate `set` statements for variables that are never read.", tag: Unnecessary);
    O127 => "O127", opt(CodeMotion, "Inline single-use variable assignment — eliminate redundant variable load by folding `set` into the use site.");
    O128 => "O128", opt(Readability, "Rewrite `[expr {[llength $L] - N}]` / `[expr {[string length $s] - N}]` to `end-(N-1)` when used as an index argument.");
    O129 => "O129", opt(ConstantFolding, "Fold a pure builtin command substitution with constant arguments (`[string length ...]`, `[join ...]`, `[format ...]`, `[dict get ...]`, …).");
    O130 => "O130", opt(Pattern, "Fold static `lappend` list build chains into a single assignment.");
    S100 => "S100", diag(Shimmer, true, "Single shimmer outside a loop — object internal representation changed.");
    S101 => "S101", diag(Shimmer, true, "Shimmer inside a loop body — per-iteration representation conversion cost.");
    S102 => "S102", diag(Shimmer, true, "Variable oscillates between two types across loop iterations.");
    S103 => "S103", diag(Shimmer, true, "Mutation of a potentially shared value copies it — Tcl duplicates a shared value before a `lappend`/`lset`/`dict` write.");
    S110 => "S110", diag(Shimmer, true, "Byte-array value coerced to a string by a string operation — binary representation corrupted.");
    T100 => "T100", diag(Taint, true, "Tainted data flows into a dangerous sink: `eval`/`uplevel`/`subst`/unbraced-`expr`/`exec` (code-execution); braced `expr` operands (numeric/type-coercion).");
    T101 => "T101", diag(Taint, true, "Tainted data flows into an output command (`puts`).");
    T102 => "T102", diag(Taint, true, "Tainted data in option position without `--` terminator — option injection risk.");
    T103 => "T103", diag_internal(Taint, true, "Tainted data in a `regexp`/`regsub` pattern — regex-injection or ReDoS risk.");
    T104 => "T104", diag(Taint, true, "Tainted data in a network-address argument (e.g. `socket`) — SSRF risk.");
    T105 => "T105", diag(Taint, true, "Tainted data in a cross-interpreter eval subcommand (`interp eval`/`invokehidden`) — code-execution risk.");
    T106 => "T106", diag_internal(Taint, true, "Already-encoded value passed through a command that re-encodes it — double-encoding.");
    Tk1001 => "TK1001", diag_internal(Tk, true, "Geometry-manager conflict — `pack` and `grid` used on the same parent.");
    Tk1002 => "TK1002", diag_internal(Tk, true, "Widget path references a non-existent parent widget.");
    Tk1003 => "TK1003", diag_internal(Tk, true, "Unknown option for a widget command.");
    W001 => "W001", diag(Warning, true, "Unknown subcommand.");
    W002 => "W002", diag(Warning, true, "Command is disabled in active dialect profile.");
    W003 => "W003", diag(Warning, true, "Expression operator not available in active dialect.");
    W004 => "W004", diag(Warning, true, "Command option is not available in the active dialect.");
    W100 => "W100", diag(Warning, true, "Unbraced expression argument — prevents byte-compilation and risks double substitution. Escalates to Error when the argument provably contains a substitution.");
    W101 => "W101", diag(Security, true, "`eval` with string concatenation — code injection risk.");
    W102 => "W102", diag(Security, true, "`subst` on variable input — code injection risk.");
    W103 => "W103", diag(Security, true, "`open` with pipeline `|` — command injection risk.");
    W104 => "W104", diag(Warning, true, "String concatenation for list building — use `lappend` instead.");
    W105 => "W105", diag(Warning, true, "Unbraced code block argument. Escalates to Error when the block provably contains a substitution (double-substitution risk).");
    W106 => "W106", diag(Warning, true, "Dangerous unbraced `switch` body — risks double substitution.");
    // W107 / W109 are the *encoding-integrity* pair: they answer
    // "are the bytes on disk the text we analysed?", where W108 answers "is
    // this character ASCII?".  A file that fails W107 makes every other
    // diagnostic's offsets suspect, so they read as a prefix to the rest of the
    // report rather than as ordinary lints.
    W107 => "W107", diag(Warning, true, "Source is not valid UTF-8 — ill-formed bytes were replaced with U+FFFD before analysis, so the analysed text is not the file on disk.");
    W108 => "W108", diag(Warning, true, "Non-ASCII characters in token content.");
    W109 => "W109", diag(Warning, true, "Source does not look like UTF-8 text — it appears to be UTF-16/UTF-32 or binary; the rest of the analysis abstains rather than reporting findings derived from mis-decoded bytes.");
    W110 => "W110", diag(Warning, true, "Use `eq`/`ne` instead of `==`/`!=` for string comparison.");
    W111 => "W111", diag(Warning, true, "Line exceeds maximum length (see `tclLsp.style.lineLength`).");
    W112 => "W112", diag(Warning, true, "Trailing whitespace.");
    W113 => "W113", diag(Warning, true, "Procedure shadows built-in command.");
    W114 => "W114", diag(Warning, true, "Redundant nested `[expr {...}]` — already in expression context.");
    W115 => "W115", diag(Warning, true, "Backslash-newline in comment silently swallows the next line.");
    W116 => "W116", diag(Warning, true, "Stub command shadows built-in command.");
    W117 => "W117", diag(Warning, true, "Stub expression definition shadows built-in function or operator.");
    W118 => "W118", diag(Warning, true, "Inconsistent line endings.");
    W120 => "W120", diag(Warning, true, "Command used without a corresponding `package require`.");
    W121 => "W121", diag(Warning, true, "Subnet mask has non-contiguous bits.");
    // W122 ("Mistyped IPv4 address, octet > 255 or leading zero") is retired:
    // it duplicated W124's SSA-traced octet check under a less precise
    // regex-based implementation, with no independent producer left in the
    // tree, and the dedup rule that suppressed it on a W124 line
    // (analyser/diagnostics.rs) is gone with it. Do not reuse "W122" for an
    // unrelated diagnostic — a stale user config disabling it should stay a
    // harmless no-op (unknown codes are silently ignored), not resurface as
    // a different check.
    W123 => "W123", diag(Hint, true, "Unresolved command — not found in registry, user procs, or `unknown` handler.");
    W124 => "W124", diag(Warning, true, "Invalid IP address literal.");
    W125 => "W125", diag(Warning, true, "Orphaned control-flow keyword used as standalone command.");
    W126 => "W126", diag(Warning, true, "Non-channel value in channel argument position.");
    W127 => "W127", diag(Warning, true, "Value not in the command's allowed set.");
    W128 => "W128", diag(Warning, true, "Command called after it was renamed or deleted earlier in this file; the call falls through to the `unknown` handler.");
    W129 => "W129", diag(Warning, true, "Command is hidden in a safe interpreter — the call raises `invalid command name` unless it is exposed or reached via `interp invokehidden`.");
    // W130-W134 are genuinely reserved: `tcl-pkg` and the
    // `tcl pkg` verbs exist and the design docs specify these diagnostics,
    // but the analyser has no `tclpkg.tcl` / `tclpkg.lock` awareness yet, so
    // no path can emit them. `diag_reserved` keeps them out of the generated
    // editor-settings catalogues (a user should not be offered a toggle for
    // a check that can never fire) while keeping them full members of
    // `DiagCode::ALL` and the published code tables.
    W130 => "W130", diag_reserved(Tclpkg, true, "tclpkg.tcl requires package but it is not in tclpkg.lock — run 'tcl pkg install'.");
    W131 => "W131", diag_reserved(Tclpkg, true, "tclpkg.lock is out of sync with tclpkg.tcl — run 'tcl pkg install'.");
    W132 => "W132", diag_reserved(Tclpkg, true, "tclpkg.lock integrity mismatch — CAS hash differs from lockfile.");
    W133 => "W133", diag_reserved(Tclpkg, true, "tclpkg.tcl directive not permitted in safe mode.");
    W134 => "W134", diag_reserved(Tclpkg, true, "Package resolved but no pkgIndex.tcl found — 'package require' will fail at runtime.");
    W135 => "W135", diag(Warning, true, "Command requires a newer package version than the resolved `package require`.");
    W136 => "W136", diag(Warning, true, "Option requires a newer package version than the resolved `package require`.");
    W137 => "W137", diag(Warning, true, "Argument value requires a newer Tcl version than the dialect provides.");
    W138 => "W138", diag(Warning, true, "Format/scan conversion requires a newer Tcl version than the dialect provides.");
    W139 => "W139", diag(Warning, true, "Command/option retired at the resolved package version — the retiring release is exclusive, so the item is gone from that release onward.");
    W140 => "W140", diag(Warning, true, "`interp eval` / `interp` subcommand targets an interpreter path never created in this file — the call raises `could not find interpreter` at run time.");
    W141 => "W141", diag(Warning, true, "Option value fails a declared shape/content check (e.g. `-errorstack` must be an even-sized list) — the option-value sibling of W127 for a value that is structurally malformed rather than outside a closed set.");
    W142 => "W142", diag(Warning, true, "Command invalid in its current lexical/dispatch context (e.g. `return` with arguments directly inside an iRules event body).");
    W143 => "W143", diag(Warning, true, "Direct call into a private `::tcl::` implementation namespace (e.g. `::tcl::dict::create`) — use the public ensemble command instead (`dict create`).");
    W144 => "W144", diag(Warning, true, "Command/subcommand/option/argument value is deprecated at the resolved package or Tcl-core version — still available, but the registry records a deprecating release.", tag: Deprecated);
    W145 => "W145", diag(Warning, true, "Ambiguous keyword abbreviation — the prefix matches more than one subcommand or option, which is a runtime error in Tcl.");
    W146 => "W146", diag(Warning, true, "Literal argument violates a registry-declared relationship or member set (for example, a trace operation list contains an operation invalid for its trace type).");
    W147 => "W147", diag(Warning, true, "Mutually exclusive command options were supplied together.");
    W148 => "W148", diag(Warning, true, "Numeral spelling is not accepted by the document's resolved Tcl release.");
    W149 => "W149", diag(Warning, true, "Argument count matches a different release of the command's signature — the call fits a version window other than the one the resolved package floor selects.");
    W150 => "W150", diag(Warning, true, "Not available across the project's declared version-target range — the item resolves at the primary target but is missing from one or more declared targets (range targeting).");
    W151 => "W151", diag(Warning, true, "Numeral changes meaning or validity across the project's declared version-target range — e.g. a leading-zero literal is octal under Tcl 8.x targets and decimal under 9.0.");
    W152 => "W152", diag(Warning, true, "A registry-declared option relation is unmet — an option or argument the call supplied requires a companion option or argument it did not (`-command` without `-channel`), or the invocation supplies none of a required set.");
    W153 => "W153", diag(Warning, true, "A valid `# tcl-lsp:` stub directive is outside a `stubs-begin` / `stubs-end` block and has no effect.");
    W154 => "W154", diag(Warning, true, "Unparenthesised operator mix with no shared reading convention groups differently from how it reads — a comparison, arithmetic or other bitwise operator under `&`/`|`/`^`, arithmetic under a shift, a comparison chain, `!` before a comparison or bitwise operator, `&&` inside `||`, arithmetic as a `?:` condition, or `-` as the base of `**`.");
    W155 => "W155", diag(Hint, false, "Unparenthesised operand whose other grouping gives a different result (any non-associative mix, such as `$a - $b + $c`, `$a + $b * $c` or `$a == 1 && $b`) — off by default, for code that makes every grouping explicit.");
    W156 => "W156", diag(Warning, true, "Value `binary scan` or `scan` stores as a signed integer compared with a constant outside the signed range — the comparison always has the same outcome; read it unsigned (a `u` field suffix, an `l` scan size), mask it (`$v & 0xff`) or compare with the signed value.");
    W159 => "W159", diag(Warning, true, "TclOO operation that Tcl refuses every time — a class among its own superclasses or mixins, a superclass that is not a class, a name that is already in use, a bad slot operation, variable or property declaration, a call after `destroy`, or a `next` with nothing left to call.");
    W200 => "W200", diag(Warning, true, "Unsigned (`u`) suffix on a `binary format`/`binary scan` field requires a newer Tcl release.");
    W201 => "W201", diag(Warning, true, "Manual path concatenation — use `file join` instead.");
    W202 => "W202", diag(Warning, true, "`binary format`/`binary scan` field letter requires a newer Tcl release — `t`, `n`, `m`, `r`, `R`, `q` and `Q` arrive in Tcl 8.5.");
    W210 => "W210", diag(Variable, true, "Variable read before set.");
    W211 => "W211", diag(Variable, true, "Variable set but never used.", tag: Unnecessary);
    W212 => "W212", diag(Variable, true, "Variable substitution where name expected (`set $x 1`, `incr $x`, `info exists $x`, etc.); the `[set $name]` indirect read is exempt.");
    W213 => "W213", diag(Variable, true, "Variable may not exist — use `unset -nocomplain` to suppress the error.");
    W214 => "W214", diag(Variable, true, "Unused proc parameter — argument is declared but never read in the procedure body.", tag: Unnecessary);
    W215 => "W215", diag(Variable, true, "Variable name unreachable via $-substitution (creatable via set/info exists/upvar but no $-form can read it).");
    W216 => "W216", diag(Variable, true, "Broken brace-form array element reference — ``${arr}(x)`` parses as scalar+literal, ``${arr($foo)}`` does not substitute the index.");
    W217 => "W217", diag(Variable, true, "`unset` unsets nothing — every argument is consumed as an option (`-nocomplain` / `--`); prefix a `-`-named variable with `--`.");
    W218 => "W218", diag(Variable, true, "`args` in a non-final parameter position is an ordinary parameter — it only collects the rest as the last formal.");
    W220 => "W220", diag(Variable, true, "Dead store — variable set but overwritten before use.", tag: Unnecessary);
    W230 => "W230", diag(Warning, true, "Constant list index out of range — lindex/lrange/lreplace silently return empty or clamp.");
    W231 => "W231", diag(Warning, true, "Constant list index out of range — lset raises a runtime error.");
    W232 => "W232", diag(Warning, true, "Constant string index out of range — string index/range/replace/insert silently return empty or no-op.");
    W233 => "W233", diag(Warning, true, "Division or modulo by a provably-zero divisor — raises 'divide by zero' at runtime.");
    W240 => "W240", diag(Warning, true, "Loop condition is a constant false — body never executes.");
    W241 => "W241", diag(Warning, true, "Loop is provably infinite — constant-true condition with no break/return, zero/wrong-direction counter step.");
    W242 => "W242", diag(Hint, false, "Loop termination cannot be proven — counter not provably modified by the loop body or step.");
    W250 => "W250", diag(Warning, true, "Instantiating an `oo::abstract` class — abstract classes cannot be created directly; use a concrete subclass.");
    W300 => "W300", diag(Security, true, "`source` with variable argument — code execution risk.");
    W301 => "W301", diag(Security, true, "`uplevel` with string-built script — injection risk.");
    W302 => "W302", diag(Security, true, "`catch` without result variable — errors are silently swallowed.");
    W303 => "W303", diag(Security, true, "Ambiguous unbounded regex repetition merits a matching-cost review (ReDoS).");
    W304 => "W304", diag(Security, true, "Missing option terminator `--` on option-bearing commands.");
    W305 => "W305", diag(Security, true, "Bidirectional formatting control character in source (Trojan Source) — the code renders to a reviewer in a different order from the one it is parsed and executed in.");
    W306 => "W306", diag(Security, true, "Substitution in literal-expected argument position.");
    W307 => "W307", diag(Security, true, "Non-literal command name — variable or command substitution as command.");
    W308 => "W308", diag(Warning, true, "Unknown TclOO method — the method is not defined on the receiver's statically-known class or any of its superclasses.");
    W309 => "W309", diag(Security, true, "`eval`/`uplevel` with `subst` — double substitution risk.");
    W310 => "W310", diag_internal(Security, true, "Hardcoded credential in a password/auth argument — store secrets outside source.");
    W311 => "W311", diag_internal(Security, true, "Channel set to `-encoding binary` with a non-binary `-translation` — may corrupt data or enable encoding-differential attacks.");
    W312 => "W312", diag_internal(Security, true, "`interp eval` with multiple or unbraced script words — concatenated like `eval`, injection risk.");
    W313 => "W313", diag(Security, true, "Destructive file operation with variable path — path-traversal risk.");
    W314 => "W314", diag(Warning, true, "Definition has no absolute (fully-qualified) name — an all-colon name or namespace segment (e.g. a proc or namespace named `:`) is reachable only by relative lookup.");
    W315 => "W315", diag(Warning, true, "Class or object definition cannot run — a `deletemethod`/`renamemethod` names a member that does not exist on the side it is scoped to (for `oo::objdefine`, on the object's own table), or renames onto a name already taken, which aborts the whole definition.");
    W316 => "W316", diag(Warning, true, "Wildcard separator or bracket expression in an address or hostname regex.");
    W317 => "W317", diag(Warning, true, "Regular-expression replacement refers to a capture group that does not exist or can never participate.");
    W318 => "W318", diag(Warning, true, "A regular-expression assertion cannot hold in its branch.");
    W319 => "W319", diag(Hint, true, "A regular-expression alternation includes an explicitly empty branch.");
    W320 => "W320", diag(Warning, true, "Every subject matched by this switch regex arm is matched by an earlier arm.");
}

impl DiagCode {
    /// Default severity for a report from the shimmer or taint analysis.
    #[must_use]
    pub const fn shimmer_taint_severity(self) -> crate::Severity {
        match self {
            Self::S103 => crate::Severity::Hint,
            Self::S100 | Self::T106 | Self::Irule3103 => crate::Severity::Info,
            _ => crate::Severity::Warning,
        }
    }

    /// The family this code belongs to, from its letter prefix.
    #[must_use]
    pub const fn family(self) -> DiagFamily {
        let s = self.as_str().as_bytes();
        if s.len() >= 5
            && s[0] == b'I'
            && s[1] == b'R'
            && s[2] == b'U'
            && s[3] == b'L'
            && s[4] == b'E'
        {
            return DiagFamily::IRule;
        }
        // `TK###` Tk-toolkit lints share the `T` prefix with taint codes but are
        // plain warnings, so classify them before the single-byte match below.
        if s.len() >= 2 && s[0] == b'T' && s[1] == b'K' {
            return DiagFamily::Warning;
        }
        match s[0] {
            b'E' => DiagFamily::Error,
            b'I' => DiagFamily::Info,
            b'S' => DiagFamily::Shimmer,
            b'T' => DiagFamily::Taint,
            b'O' => DiagFamily::Optimisation,
            // `W###`, the host-config families (`BIGIP####`, `IAPP####`,
            // `SSLIC####`) and the XC translatability family (`XC###`) fall
            // through here, as does any future prefix: `DiagFamily` is the
            // coarse severity-shaped grouping the `is_error` / `is_optimisation`
            // gates key on, not a per-family registry.
            _ => DiagFamily::Warning,
        }
    }

    /// True for optimiser rewrite codes (`O###`) — replaces the scattered
    /// `code.starts_with('O')` checks the master optimiser switch keys on.
    #[must_use]
    pub const fn is_optimisation(self) -> bool {
        matches!(self.family(), DiagFamily::Optimisation)
    }

    /// True for hard-error codes (`E###`) — replaces the scattered
    /// `code.starts_with('E')` "did any error fire?" gates.
    #[must_use]
    pub const fn is_error(self) -> bool {
        matches!(self.family(), DiagFamily::Error)
    }

    /// Whether this code predicts that running the script raises an error, so
    /// that a script meant to raise one has it as its subject.
    #[must_use]
    pub const fn predicts_runtime_error(self) -> bool {
        self.is_error()
            || matches!(
                self,
                Self::W001
                    | Self::W002
                    | Self::W004
                    | Self::W123
                    | Self::W127
                    | Self::W128
                    | Self::W129
            )
    }

    /// Whether the analyser emits this code **speculatively from a single file**
    /// and a later workspace / cross-file resolution pass may *refine it away*.
    /// Such a code is not stable until the deep diagnostics pass has consulted
    /// the workspace package database and the cross-file source graph, so it is
    /// the only kind held back from the progressive **fast tier**:
    /// publishing it un-refined would resurface a startup false positive
    /// (e.g. W120 before the workspace package database is available) that
    /// the deep pass then retracts.
    ///
    /// The set is intentionally tiny and intrinsic to what these codes *mean*:
    ///
    /// - **W120** — "command used without a corresponding `package require`":
    ///   suppressed once the workspace package database shows the command's
    ///   package is (transitively) available (`refine_workspace_w120`).
    /// - **W123** — "unresolved command": suppressed once the package database
    ///   resolves it (`refine_workspace_w123`) or a workspace proc defines
    ///   it (the cross-file `project_diagnostics` pass).
    ///
    /// Codes that the deep pass only ever *adds* (compiler / optimiser findings,
    /// synthesised cross-file arity) are **not** listed here: they are simply
    /// absent from the fast tier and appear when the deep tier lands, which is
    /// additive, never a retraction.  This is the single source of truth for the
    /// classification — consumers (the LSP fast-tier partition) fetch it rather
    /// than re-encoding the code set.
    #[must_use]
    pub const fn refined_by_workspace(self) -> bool {
        matches!(self, Self::W120 | Self::W123)
    }

    /// The one-line description rendered in the published code tables.
    #[must_use]
    pub const fn description(self) -> &'static str {
        match self.doc_row() {
            DocRow::Diagnostic { description, .. } | DocRow::Optimisation { description, .. } => {
                description
            }
        }
    }

    /// The LSP `DiagnosticTag` this code carries, if any — the single source
    /// consumers read when populating `Diagnostic.tags` on the wire.
    ///
    /// See [`DiagTag`] for why this is table data rather than a `match` in the
    /// LSP server, and for what each tag means to an editor.
    ///
    /// ```
    /// use tcl_core_types::{DiagCode, DiagTag};
    ///
    /// // An unused proc parameter renders faded.
    /// assert_eq!(DiagCode::W214.lsp_tag(), Some(DiagTag::Unnecessary));
    /// assert_eq!(DiagCode::W214.lsp_tag().map(DiagTag::lsp_value), Some(1));
    ///
    /// // A deprecated iRules command renders struck through.
    /// assert_eq!(DiagCode::Irule2002.lsp_tag(), Some(DiagTag::Deprecated));
    ///
    /// // "Read before set" is a real defect, not dead code — never faded.
    /// assert_eq!(DiagCode::W210.lsp_tag(), None);
    /// ```
    #[must_use]
    pub const fn lsp_tag(self) -> Option<DiagTag> {
        match self.doc_row() {
            DocRow::Diagnostic { tag, .. } | DocRow::Optimisation { tag, .. } => tag,
        }
    }

    /// The optimisation category, for `O###` codes (`None` for diagnostics).
    #[must_use]
    pub const fn opt_category(self) -> Option<OptCategory> {
        match self.doc_row() {
            DocRow::Optimisation { category, .. } => Some(category),
            DocRow::Diagnostic { .. } => None,
        }
    }

    /// The documentation section, for diagnostics (`None` for `O###` codes).
    #[must_use]
    pub const fn diag_section(self) -> Option<DiagSection> {
        match self.doc_row() {
            DocRow::Diagnostic { section, .. } => Some(section),
            DocRow::Optimisation { .. } => None,
        }
    }

    /// Whether the code is emitted by default — the table's `Default` column.
    /// Optimisations are always on within their profile, so they report `true`.
    #[must_use]
    pub const fn default_on(self) -> bool {
        match self.doc_row() {
            DocRow::Diagnostic { default_on, .. } => default_on,
            DocRow::Optimisation { .. } => true,
        }
    }
}

impl fmt::Display for DiagCode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The complete intended tag map. Asserted **exhaustively**
    /// against the table below so a stray `tag:` on an unrelated row — which
    /// would silently fade or strike through a diagnostic the user needs to
    /// see — fails the build.
    const TAGGED: &[(DiagCode, DiagTag)] = &[
        // `Unnecessary` — "you wrote this and nothing reads it".
        (DiagCode::W211, DiagTag::Unnecessary), // variable set but never used
        (DiagCode::W214, DiagTag::Unnecessary), // unused proc parameter
        (DiagCode::W220, DiagTag::Unnecessary), // dead store
        (DiagCode::O126, DiagTag::Unnecessary), // dead-assignment rewrite
        // `Deprecated` — every code whose *producer* reads deprecation data
        // out of the command / event registry.
        (DiagCode::W144, DiagTag::Deprecated), // deprecated at resolved version
        (DiagCode::Irule1003, DiagTag::Deprecated), // deprecated iRules event
        (DiagCode::Irule2001, DiagTag::Deprecated), // deprecated `matchclass`
        (DiagCode::Irule2002, DiagTag::Deprecated), // deprecated iRules command
    ];

    #[test]
    fn lsp_tags_are_exactly_the_intended_set() {
        for &(code, tag) in TAGGED {
            assert_eq!(code.lsp_tag(), Some(tag), "{code} should carry {tag:?}");
        }
        for &code in DiagCode::ALL {
            let expected = TAGGED.iter().find(|(c, _)| *c == code).map(|(_, t)| *t);
            assert_eq!(
                code.lsp_tag(),
                expected,
                "{code} carries an unintended tag — see the `TAGGED` table"
            );
        }
    }

    /// The false-positive guard the `Unnecessary` tag most needs: codes that
    /// look adjacent to "unused" but describe a genuine **defect**. Fading a
    /// defect would hide it from the user instead of drawing their eye to it.
    #[test]
    fn defect_codes_are_never_faded() {
        for code in [
            DiagCode::W210, // variable read before set — a real bug
            DiagCode::W213, // variable may not exist — a real bug
            DiagCode::W212, // `set $x` — a real bug
            DiagCode::W215, // name unreachable via $-substitution
            DiagCode::E002, // too few arguments
        ] {
            assert_eq!(code.lsp_tag(), None, "{code} must not be faded");
        }
    }

    #[test]
    fn diag_tag_lsp_values_match_the_protocol() {
        // LSP 3.15 `DiagnosticTag`: Unnecessary = 1, Deprecated = 2.
        assert_eq!(DiagTag::Unnecessary.lsp_value(), 1);
        assert_eq!(DiagTag::Deprecated.lsp_value(), 2);
    }

    #[test]
    fn encoding_integrity_codes_exist_and_are_untagged() {
        // The three encoding codes are ordinary, user-toggleable
        // diagnostics — neither internal nor reserved — and carry no
        // presentation tag (a mis-decoded file is not "unnecessary" code).
        for code in [DiagCode::W107, DiagCode::W109, DiagCode::W305] {
            assert!(!code.is_internal(), "{code} should be user-configurable");
            assert!(!code.is_reserved(), "{code} has a real producer");
            assert_eq!(code.lsp_tag(), None);
        }
        assert_eq!(DiagCode::W107.diag_section(), Some(DiagSection::Warning));
        assert_eq!(DiagCode::W109.diag_section(), Some(DiagSection::Warning));
        // W305 is a review-integrity finding, so it groups with the security
        // lints rather than with the W108 style check.
        assert_eq!(DiagCode::W305.diag_section(), Some(DiagSection::Security));
    }

    #[test]
    fn display_and_from_str_round_trip() {
        for &code in DiagCode::ALL {
            assert_eq!(DiagCode::from_str(code.as_str()), Ok(code));
        }
    }

    #[test]
    fn unknown_code_is_rejected() {
        assert_eq!(DiagCode::from_str("W999"), Err(UnknownDiagCode));
        assert_eq!(DiagCode::from_str("nonsense"), Err(UnknownDiagCode));
    }

    #[test]
    fn strings_are_unique() {
        let mut seen: heapless_set::Set = heapless_set::Set::new();
        for &code in DiagCode::ALL {
            assert!(
                seen.insert(code.as_str()),
                "duplicate spelling {}",
                code.as_str()
            );
        }
    }

    #[test]
    fn refined_by_workspace_is_exactly_w120_and_w123() {
        // The progressive fast tier holds back exactly the codes a
        // workspace / cross-file pass can retract.  Pin the whole set so it
        // cannot silently grow (which would delay a stable diagnostic) or shrink
        // (which would resurface a startup false positive).
        for &code in DiagCode::ALL {
            let expected = matches!(code, DiagCode::W120 | DiagCode::W123);
            assert_eq!(
                code.refined_by_workspace(),
                expected,
                "{code} misclassified: refined_by_workspace must be true iff the \
                 code is W120 or W123",
            );
        }
        assert!(DiagCode::W120.refined_by_workspace());
        assert!(DiagCode::W123.refined_by_workspace());
        assert!(!DiagCode::W121.refined_by_workspace());
        assert!(!DiagCode::E002.refined_by_workspace());
        assert!(!DiagCode::O111.refined_by_workspace());
    }

    #[test]
    fn w308_documents_the_tcloo_unknown_method_check() {
        // W308 is the TclOO unknown-method diagnostic (emitted by
        // `tcl_diagnostics::analyser::diagnostics::var_command`). A historical
        // mislabel described it as a `subst`-without-`-nocommands` *security*
        // warning — a check no emitter ever produced (that hazard is covered by
        // W102 / the T100 taint sink gate). Pin the catalogue to the check the
        // code actually performs so hover, `--disable`, and the editor settings
        // panels can't drift back.
        assert_eq!(DiagCode::W308.diag_section(), Some(DiagSection::Warning));
        let desc = DiagCode::W308.description();
        assert!(
            desc.contains("method"),
            "W308 must describe the unknown-method check, got: {desc}"
        );
        assert!(
            !desc.contains("subst"),
            "W308 must no longer be labelled the subst check, got: {desc}"
        );
    }

    #[test]
    fn families_are_classified() {
        assert_eq!(DiagCode::W210.family(), DiagFamily::Warning);
        assert_eq!(DiagCode::E001.family(), DiagFamily::Error);
        assert_eq!(DiagCode::O100.family(), DiagFamily::Optimisation);
        assert_eq!(DiagCode::T100.family(), DiagFamily::Taint);
        assert_eq!(DiagCode::S100.family(), DiagFamily::Shimmer);
        assert_eq!(DiagCode::I230.family(), DiagFamily::Info);
        assert_eq!(DiagCode::Irule3102.family(), DiagFamily::IRule);
        assert!(DiagCode::O129.is_optimisation());
        assert!(!DiagCode::W210.is_optimisation());
    }

    #[test]
    fn doc_metadata_is_consistent() {
        for &code in DiagCode::ALL {
            // Every code carries a non-empty description.
            assert!(
                !code.description().is_empty(),
                "{} has an empty description",
                code.as_str()
            );
            // The two metadata shapes line up with `is_optimisation()`:
            // optimisations carry a category, diagnostics carry a section.
            match code.doc_row() {
                DocRow::Optimisation { .. } => {
                    assert!(code.is_optimisation(), "{} is not O-family", code.as_str());
                    assert!(code.opt_category().is_some());
                    assert!(code.diag_section().is_none());
                }
                DocRow::Diagnostic { .. } => {
                    assert!(!code.is_optimisation(), "{} is O-family", code.as_str());
                    assert!(code.diag_section().is_some());
                    assert!(code.opt_category().is_none());
                }
            }
        }
    }

    #[test]
    fn is_error_matches_error_family() {
        for &code in DiagCode::ALL {
            assert_eq!(
                code.is_error(),
                code.family() == DiagFamily::Error,
                "{} is_error disagrees with family",
                code.as_str()
            );
        }
        assert!(DiagCode::E001.is_error());
        assert!(!DiagCode::W210.is_error());
    }

    #[test]
    fn default_on_is_total_and_true_for_optimisations() {
        for &code in DiagCode::ALL {
            // Every code answers default_on without panicking; optimisations
            // are always on within their profile.
            let on = code.default_on();
            if code.is_optimisation() {
                assert!(on, "{} optimisation must be default-on", code.as_str());
            }
        }
    }

    #[test]
    fn internal_flag_classifies_non_configurable_codes() {
        use core::str::FromStr;
        // Internal — always-on parse/structure errors, host-config validators,
        // and translation markers; excluded from the user-configurable editor
        // settings.  The internal codes are the E20x/E10x/E004 parse errors,
        // IRULE3103/5003/6001 flow internals, TK100x, and W31x; E204–E207 are
        // the parse-error siblings of E201–E203.
        for s in [
            "E004",
            "E100",
            "E101",
            "E102",
            "E103",
            "E201",
            "E202",
            "E203",
            "E204",
            "E205",
            "E206",
            "E207",
            "IRULE3103",
            "IRULE5003",
            "IRULE6001",
            "T103",
            "T106",
            "TK1001",
            "TK1002",
            "TK1003",
            "W310",
            "W311",
            "W312",
        ] {
            assert!(
                DiagCode::from_str(s).unwrap().is_internal(),
                "{s} must be internal"
            );
        }
        // User-configurable — regular lints, taint/security warnings (including
        // IRULE3004/T104/T105), and iRules flow
        // checks are all togglable, so never internal.
        for s in [
            "E001",
            "W001",
            "W210",
            "IRULE1001",
            "IRULE3001",
            "IRULE3004",
            "T101",
            "T104",
            "T105",
        ] {
            assert!(
                !DiagCode::from_str(s).unwrap().is_internal(),
                "{s} must be user-configurable (not internal)"
            );
        }
        // Optimisations are never internal.
        for &code in DiagCode::ALL {
            if code.is_optimisation() {
                assert!(!code.is_internal(), "{} opt is not internal", code.as_str());
            }
        }
    }

    #[test]
    fn reserved_flag_classifies_the_tclpkg_family_issue_1317() {
        use core::str::FromStr;
        // W130-W134 (tclpkg lockfile/CAS/installer/policy) are documented and
        // specified but not yet emitted by the analyser — the
        // `reserved` flag keeps them out of the generated editor-settings
        // catalogues (a setting that always does nothing would be
        // misleading) while they stay full members of `DiagCode::ALL` and
        // the published code tables. `reserved` and `internal` are
        // orthogonal: a reserved code is not internal (it will eventually
        // become an ordinary user-configurable code once implemented).
        for s in ["W130", "W131", "W132", "W133", "W134"] {
            let code = DiagCode::from_str(s).unwrap();
            assert!(code.is_reserved(), "{s} must be reserved");
            assert!(!code.is_internal(), "{s} must not be internal");
        }
        // Ordinary user-configurable codes, internal codes, and
        // optimisations must never be reserved.
        for s in ["E001", "W001", "W210", "IRULE1001", "T101"] {
            assert!(
                !DiagCode::from_str(s).unwrap().is_reserved(),
                "{s} must not be reserved"
            );
        }
        for s in ["E004", "W310", "TK1001"] {
            assert!(
                !DiagCode::from_str(s).unwrap().is_reserved(),
                "{s} (internal) must not also be reserved"
            );
        }
        for &code in DiagCode::ALL {
            if code.is_optimisation() {
                assert!(!code.is_reserved(), "{} opt is not reserved", code.as_str());
            }
        }
        // W122 is retired outright (not reserved) — it must not parse as a
        // DiagCode at all.
        assert!(DiagCode::from_str("W122").is_err());
    }

    /// Issue #2121: the `XC###` translatability family lives in the code
    /// table like every other family, so `DiagCode::from_str` answers for it
    /// and `lsp_tag` / `is_optimisation` / the editor-settings surface can be
    /// asked about an XC code at all. Before the fix none of these spellings
    /// parsed, so every XC diagnostic fell out of `apply_diagnostic_tags`
    /// and out of every code-table query.
    #[test]
    fn xc_family_is_in_the_code_table_issue_2121() {
        use core::str::FromStr;
        // Every code `f5-xc` can construct, exactly as it is spelled on the
        // wire. `XC104` and `XC202` are absent from the producer, so they are
        // absent here too.
        for s in [
            "XC100", "XC101", "XC102", "XC103", "XC105", "XC106", "XC107", "XC200", "XC201",
            "XC203", "XC250", "XC300", "XC301",
        ] {
            let code = DiagCode::from_str(s).unwrap_or_else(|_| panic!("{s} must be a DiagCode"));
            assert_eq!(code.as_str(), s);
            assert_eq!(
                code.diag_section(),
                Some(DiagSection::Xc),
                "{s} belongs to the xc section"
            );
            assert!(code.default_on(), "{s} is emitted by default");
            // User-configurable (the server honours `tclLsp.diagnostics.<CODE>`
            // for them) and really emitted, so neither internal nor reserved.
            assert!(!code.is_internal(), "{s} must be user-configurable");
            assert!(!code.is_reserved(), "{s} has a real producer");
            assert!(!code.is_optimisation(), "{s} is not an optimisation");
            assert!(!code.description().is_empty(), "{s} needs a description");
        }
        // Gaps in the family are gaps in the table: no producer emits these.
        assert!(DiagCode::from_str("XC104").is_err());
        assert!(DiagCode::from_str("XC202").is_err());
    }

    #[test]
    fn diag_section_as_str_covers_every_variant() {
        use DiagSection::*;
        for (section, key) in [
            (Error, "error"),
            (Warning, "warning"),
            (Variable, "variable"),
            (Security, "security"),
            (Hint, "hint"),
            (Shimmer, "shimmer"),
            (Taint, "taint"),
            (Tk, "tk"),
            (Irules, "irules"),
            (IrulesSecurity, "irules_security"),
            (IrulesVariable, "irules_variable"),
            (Bigip, "bigip"),
            (Xc, "xc"),
            (Sslic, "sslictcl"),
            (Tclpkg, "tclpkg"),
        ] {
            assert_eq!(section.as_str(), key);
        }
    }

    #[test]
    fn xc_codes_are_user_configurable_and_untagged() {
        // The XC family is gated by the `xcDiagnostics` switch and then
        // toggled per code like any other diagnostic, so it is neither
        // internal nor reserved, and a translatability note is never faded
        // or struck through.
        let xc = DiagCode::ALL
            .iter()
            .copied()
            .filter(|c| c.diag_section() == Some(DiagSection::Xc));
        assert_eq!(xc.clone().count(), 13);
        for code in xc {
            assert!(code.as_str().starts_with("XC"), "{code}");
            assert!(!code.is_internal(), "{code} must be user-configurable");
            assert!(!code.is_reserved(), "{code} has a producer in f5-xc");
            assert!(code.default_on(), "{code} is on within its family switch");
            assert_eq!(code.lsp_tag(), None, "{code} carries no tag");
            assert_eq!(code.family(), DiagFamily::Warning);
        }
    }

    #[test]
    fn opt_category_as_str_and_profiles() {
        use OptCategory::*;
        for (cat, key) in [
            (Readability, "readability"),
            (ConstantFolding, "constant_folding"),
            (Pattern, "pattern"),
            (Dce, "dce"),
            (CodeMotion, "code_motion"),
            (Recursion, "recursion"),
        ] {
            assert_eq!(cat.as_str(), key);
        }
        // readability profile enables only Readability.
        assert!(Readability.in_readability_profile());
        assert!(!ConstantFolding.in_readability_profile());
        assert!(!Dce.in_readability_profile());
        // standard profile enables readability + constant folding + pattern.
        assert!(Readability.in_standard_profile());
        assert!(ConstantFolding.in_standard_profile());
        assert!(Pattern.in_standard_profile());
        assert!(!Dce.in_standard_profile());
        assert!(!CodeMotion.in_standard_profile());
        assert!(!Recursion.in_standard_profile());
    }

    #[test]
    fn diag_code_display_matches_as_str() {
        use core::fmt::Write;
        for &code in DiagCode::ALL {
            let mut buf: heapless_fmt::Buf = heapless_fmt::Buf::new();
            write!(buf, "{code}").unwrap();
            assert_eq!(buf.as_str(), code.as_str());
        }
    }

    #[test]
    fn unknown_diag_code_displays_message() {
        use core::fmt::Write;
        // Render `UnknownDiagCode` through Display (exercises the fmt impl).
        let mut buf: heapless_fmt::Buf = heapless_fmt::Buf::new();
        write!(buf, "{UnknownDiagCode}").unwrap();
        assert_eq!(buf.as_str(), "unknown diagnostic code");
    }

    /// Minimal `no_std` `fmt::Write` sink so the Display test needs no `String`.
    mod heapless_fmt {
        pub struct Buf {
            bytes: [u8; 64],
            len: usize,
        }
        impl Buf {
            pub const fn new() -> Self {
                Self {
                    bytes: [0; 64],
                    len: 0,
                }
            }
            pub fn as_str(&self) -> &str {
                core::str::from_utf8(&self.bytes[..self.len]).unwrap()
            }
        }
        impl core::fmt::Write for Buf {
            fn write_str(&mut self, s: &str) -> core::fmt::Result {
                let b = s.as_bytes();
                if self.len + b.len() > self.bytes.len() {
                    return Err(core::fmt::Error);
                }
                self.bytes[self.len..self.len + b.len()].copy_from_slice(b);
                self.len += b.len();
                Ok(())
            }
        }
    }

    /// Tiny `no_std` set for the uniqueness test (avoids pulling in std).
    mod heapless_set {
        pub struct Set {
            items: [&'static str; 512],
            len: usize,
        }
        impl Set {
            pub const fn new() -> Self {
                Self {
                    items: [""; 512],
                    len: 0,
                }
            }
            pub fn insert(&mut self, s: &'static str) -> bool {
                let mut i = 0;
                while i < self.len {
                    if self.items[i] == s {
                        return false;
                    }
                    i += 1;
                }
                self.items[self.len] = s;
                self.len += 1;
                true
            }
        }
    }
}
