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

//! Registry-side taint metadata queries.
//!
//! Registry-owned source, sink and sanitiser descriptors serve compiler
//! taint analysis through selected invocation facts.

use crate::documentation::{DocumentationAnnotation, DocumentationExample};
use crate::registry::CommandRegistry;
use crate::traits::Traits;
use crate::types::TclType;
use bitflags::bitflags;
use tcl_core_types::DiagCode;
use tcl_dialect::model::SurfaceQuery;

bitflags! {
    /// Properties carried by a tainted value — the taint *colour* lattice.
    ///
    /// Colours compose with
    /// `|`; the lattice *join* of two colours is their intersection
    /// (`&`): a property only survives a control-flow merge when every
    /// incoming path proves it.
    ///
    /// This is the registry-owned definition of the colour set so spec
    /// data (`taint_transform`, `taint_double_encode_colour`,
    /// `taint_sink_safe_colour`) can name colours, and the consumer
    /// (`tcl_compiler::taint`) re-exports it rather than maintaining a
    /// parallel copy.
    ///
    /// Bit layout matches the existing `tcl_compiler::taint::TaintColour`
    /// for bits 0..=14; `PATH_JOINED` (`file join` output) and `CHANNEL`
    /// (I/O channel handle) extend it to the full colour set.
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
    pub struct TaintColour: u32 {
        /// Value is attacker-controlled.
        const TAINTED            = TaintColourAtom::Tainted as u32;
        /// Always starts with `/` (`HTTP::uri`, `HTTP::path`).
        const PATH_PREFIXED      = TaintColourAtom::PathPrefixed as u32;
        /// Provably starts with a non-`-` literal.
        const NON_DASH_PREFIXED  = TaintColourAtom::NonDashPrefixed as u32;
        /// Proven to contain no CR/LF characters.
        const CRLF_FREE          = TaintColourAtom::CrlfFree as u32;
        /// Token-safe atom (no shell metachar splitting).
        const SHELL_ATOM         = TaintColourAtom::ShellAtom as u32;
        /// Canonical Tcl list representation.
        const LIST_CANONICAL     = TaintColourAtom::ListCanonical as u32;
        /// Regex-escaped literal payload.
        const REGEX_LITERAL      = TaintColourAtom::RegexLiteral as u32;
        /// Path has been normalised (no raw traversal form).
        const PATH_NORMALISED    = TaintColourAtom::PathNormalised as u32;
        /// Normalised path verified within an intended directory.
        const PATH_BOUNDED       = TaintColourAtom::PathBounded as u32;
        /// Valid HTTP header-token charset.
        const HEADER_TOKEN_SAFE  = TaintColourAtom::HeaderTokenSafe as u32;
        /// HTML-escaped text context.
        const HTML_ESCAPED       = TaintColourAtom::HtmlEscaped as u32;
        /// URL-encoded text context.
        const URL_ENCODED        = TaintColourAtom::UrlEncoded as u32;
        /// IPv4 or IPv6 address (digits, dots, colons).
        const IP_ADDRESS         = TaintColourAtom::IpAddress as u32;
        /// Integer 0-65535.
        const PORT               = TaintColourAtom::Port as u32;
        /// Fully qualified domain name.
        const FQDN               = TaintColourAtom::Fqdn as u32;
        /// Assembled via `[file join]` (portable, not canonicalised).
        const PATH_JOINED        = TaintColourAtom::PathJoined as u32;
        /// I/O channel handle (`open`, `socket`, `chan create`, `HSL::open`).
        const CHANNEL            = TaintColourAtom::Channel as u32;
    }
}

/// One atomic [`TaintColour`] declaration.
///
/// This owner-defined enum is the compile-time exhaustiveness boundary for
/// consumers that mirror the colour lattice. Adding a registry colour requires
/// adding an atom here, which makes every downstream exhaustive match fail to
/// compile until it maps the new declaration deliberately.
#[repr(u32)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TaintColourAtom {
    /// [`TaintColour::TAINTED`].
    Tainted = 1 << 0,
    /// [`TaintColour::PATH_PREFIXED`].
    PathPrefixed = 1 << 1,
    /// [`TaintColour::NON_DASH_PREFIXED`].
    NonDashPrefixed = 1 << 2,
    /// [`TaintColour::CRLF_FREE`].
    CrlfFree = 1 << 3,
    /// [`TaintColour::SHELL_ATOM`].
    ShellAtom = 1 << 4,
    /// [`TaintColour::LIST_CANONICAL`].
    ListCanonical = 1 << 5,
    /// [`TaintColour::REGEX_LITERAL`].
    RegexLiteral = 1 << 6,
    /// [`TaintColour::PATH_NORMALISED`].
    PathNormalised = 1 << 7,
    /// [`TaintColour::PATH_BOUNDED`].
    PathBounded = 1 << 8,
    /// [`TaintColour::HEADER_TOKEN_SAFE`].
    HeaderTokenSafe = 1 << 9,
    /// [`TaintColour::HTML_ESCAPED`].
    HtmlEscaped = 1 << 10,
    /// [`TaintColour::URL_ENCODED`].
    UrlEncoded = 1 << 11,
    /// [`TaintColour::IP_ADDRESS`].
    IpAddress = 1 << 12,
    /// [`TaintColour::PORT`].
    Port = 1 << 13,
    /// [`TaintColour::FQDN`].
    Fqdn = 1 << 14,
    /// [`TaintColour::PATH_JOINED`].
    PathJoined = 1 << 15,
    /// [`TaintColour::CHANNEL`].
    Channel = 1 << 16,
}

impl TaintColourAtom {
    /// Every registry-defined colour atom, in stable bit order.
    pub const ALL: [Self; 17] = [
        Self::Tainted,
        Self::PathPrefixed,
        Self::NonDashPrefixed,
        Self::CrlfFree,
        Self::ShellAtom,
        Self::ListCanonical,
        Self::RegexLiteral,
        Self::PathNormalised,
        Self::PathBounded,
        Self::HeaderTokenSafe,
        Self::HtmlEscaped,
        Self::UrlEncoded,
        Self::IpAddress,
        Self::Port,
        Self::Fqdn,
        Self::PathJoined,
        Self::Channel,
    ];

    /// Rust spelling used by specs and registry browsers.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Tainted => "TAINTED",
            Self::PathPrefixed => "PATH_PREFIXED",
            Self::NonDashPrefixed => "NON_DASH_PREFIXED",
            Self::CrlfFree => "CRLF_FREE",
            Self::ShellAtom => "SHELL_ATOM",
            Self::ListCanonical => "LIST_CANONICAL",
            Self::RegexLiteral => "REGEX_LITERAL",
            Self::PathNormalised => "PATH_NORMALISED",
            Self::PathBounded => "PATH_BOUNDED",
            Self::HeaderTokenSafe => "HEADER_TOKEN_SAFE",
            Self::HtmlEscaped => "HTML_ESCAPED",
            Self::UrlEncoded => "URL_ENCODED",
            Self::IpAddress => "IP_ADDRESS",
            Self::Port => "PORT",
            Self::Fqdn => "FQDN",
            Self::PathJoined => "PATH_JOINED",
            Self::Channel => "CHANNEL",
        }
    }

    /// Resolve the spelling used by specs and registry browsers.
    #[must_use]
    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.iter().copied().find(|item| item.name() == name)
    }

    /// Short author-facing description, owned with the colour declaration.
    #[must_use]
    pub const fn summary(self) -> &'static str {
        match self {
            Self::Tainted => "attacker-controlled",
            Self::PathPrefixed => "guaranteed to start with a path separator",
            Self::NonDashPrefixed => "cannot begin with `-` (option-injection safe)",
            Self::CrlfFree => "contains no CR or LF (header-injection safe)",
            Self::ShellAtom => "a single shell atom (exec-safe)",
            Self::ListCanonical => "canonical list form (eval-safe)",
            Self::RegexLiteral => "quoted as a regex literal",
            Self::PathNormalised => "path-normalised",
            Self::PathBounded => "bounded within a known path root",
            Self::HeaderTokenSafe => "safe as an HTTP header token",
            Self::HtmlEscaped => "HTML-escaped",
            Self::UrlEncoded => "URL-encoded",
            Self::IpAddress => "a validated IP address",
            Self::Port => "a validated port number",
            Self::Fqdn => "a validated fully-qualified domain name",
            Self::PathJoined => "produced by `file join`",
            Self::Channel => "an I/O channel handle",
        }
    }

    /// Registry-owned source → transform → sink example for this colour.
    /// The exhaustive match makes missing documentation a compile error.
    #[must_use]
    pub const fn example(self) -> DocumentationExample {
        macro_rules! taint_flow {
            ($code:literal; $(($line:literal, $needle:literal, $label:literal)),+ $(,)?) => {
                {
                    const ANNOTATIONS: &[DocumentationAnnotation] =
                        &[$(DocumentationAnnotation::new($line, $needle, $label)),+];
                    DocumentationExample::new($code, ANNOTATIONS)
                }
            };
        }
        match self {
            Self::Tainted => {
                taint_flow!("set user [gets stdin]\nset copy $user\nputs $copy"; (0, "[gets stdin]", "introduces attacker-controlled data"), (1, "$user", "propagates without protection"), (2, "puts $copy", "reaches an output sink and reports T101"))
            }
            Self::PathPrefixed => {
                taint_flow!("set uri [HTTP::uri]\nset path [string range $uri 0 end]\nopen $path r"; (0, "HTTP::uri", "returns tainted data that starts with /"), (1, "$uri", "retains the path-prefix proof"), (2, "open $path r", "uses the absolute path but still requires a bounded-root proof"))
            }
            Self::NonDashPrefixed => {
                taint_flow!("set user [gets stdin]\nset value \"value:$user\"\nexec helper -- $value"; (0, "[gets stdin]", "introduces attacker-controlled data"), (1, "value:$user", "adds a literal non-dash prefix"), (2, "-- $value", "cannot be reinterpreted as an option"))
            }
            Self::CrlfFree => {
                taint_flow!("set user [gets stdin]\nset clean [string map {\"\\r\" {} \"\\n\" {}} $user]\nHTTP::header replace X-Value $clean"; (0, "[gets stdin]", "may contain header delimiters"), (1, "string map", "removes CR and LF"), (2, "$clean", "is safe from header splitting at the sink"))
            }
            Self::ShellAtom => {
                taint_flow!("set host [gets stdin]\nset atom [mypkg::shell_atom $host]\nexec ping -c 1 $atom"; (0, "[gets stdin]", "introduces attacker-controlled text"), (1, "mypkg::shell_atom", "a pack validator declares SHELL_ATOM as its transform; no shipped command proves it"), (2, "exec ping -c 1 $atom", "accepts SHELL_ATOM as its safe colour, so T100 stays quiet"))
            }
            Self::ListCanonical => {
                taint_flow!("set user [gets stdin]\nset command [list puts $user]\neval $command"; (0, "[gets stdin]", "introduces attacker-controlled text"), (1, "list puts $user", "quotes it into canonical list form"), (2, "eval $command", "evaluates fixed structure with the value as one word"))
            }
            Self::RegexLiteral => {
                taint_flow!("set user [gets stdin]\nset literal [regsub -all {[][{}()*+?.\\\\^$|]} $user {\\\\&}]\nregexp $literal $document"; (0, "[gets stdin]", "may contain regex syntax"), (1, "regsub -all", "escapes metacharacters"), (2, "$literal", "is consumed as literal pattern text"))
            }
            Self::PathNormalised => {
                taint_flow!("set user [gets stdin]\nset normal [file normalize $user]\nopen $normal r"; (0, "[gets stdin]", "may contain traversal components"), (1, "file normalize $user", "canonicalises the path shape"), (2, "open $normal r", "still needs a bounded-root check before access"))
            }
            Self::PathBounded => {
                taint_flow!("set user [gets stdin]\nset path [file normalize [file join /srv/data $user]]\nif {![string match /srv/data/* $path]} { error outside-root }\nopen $path r"; (0, "[gets stdin]", "supplies an untrusted relative path"), (1, "file normalize", "resolves traversal"), (2, "string match /srv/data/* $path", "is the branch guard that proves the path stays under the root"), (3, "open $path r", "receives the bounded path"))
            }
            Self::HeaderTokenSafe => {
                taint_flow!("set name [HTTP::header value X-Name]\nset token [mypkg::header_token $name]\nHTTP::header replace $token value"; (0, "HTTP::header value X-Name", "returns a client-controlled header value"), (1, "mypkg::header_token", "a pack validator declares HEADER_TOKEN_SAFE; no shipped command proves it"), (2, "HTTP::header replace $token", "accepts it in the header-name position, so IRULE3002 stays quiet"))
            }
            Self::HtmlEscaped => {
                taint_flow!("set term [HTTP::query]\nset shown [string map {& &amp; < &lt; > &gt; {\"} &quot; ' &#39;} $term]\nHTTP::respond 200 content \"<p>$shown</p>\""; (0, "HTTP::query", "returns client-controlled query text"), (1, "string map", "escapes & < > \" ' with a literal mapping and adds HTML_ESCAPED; BIG-IP has no HTML::encode"), (2, "$shown", "is emitted in HTML text context without IRULE3001"))
            }
            Self::UrlEncoded => {
                taint_flow!("set term [HTTP::query]\nset encoded [URI::encode $term]\nHTTP::redirect \"/search?q=$encoded\""; (0, "HTTP::query", "may contain URL delimiters"), (1, "URI::encode $term", "percent-encodes the component and adds URL_ENCODED"), (2, "$encoded", "is inserted as one query value"))
            }
            Self::IpAddress => {
                taint_flow!("when CLIENT_ACCEPTED {\n    set client [IP::client_addr]\n    log local0. \"from $client\"\n}"; (1, "IP::client_addr", "returns client-influenced data already carrying IP_ADDRESS"), (2, "$client", "keeps the validated-address proof into the log"))
            }
            Self::Port => {
                taint_flow!("when CLIENT_ACCEPTED {\n    set port [TCP::client_port]\n    log local0. \"port $port\"\n}"; (1, "TCP::client_port", "returns client-influenced data already carrying PORT"), (2, "$port", "keeps the port-domain proof"))
            }
            Self::Fqdn => {
                taint_flow!("when CLIENTSSL_CLIENTHELLO {\n    set name [SSL::sni name]\n    log local0. \"sni $name\"\n}"; (1, "SSL::sni name", "returns the client's server name already carrying FQDN"), (2, "$name", "keeps the domain-name proof"))
            }
            Self::PathJoined => {
                taint_flow!("set user [gets stdin]\nset path [file join /srv/data $user]\nopen $path r"; (0, "[gets stdin]", "supplies an untrusted path component"), (1, "file join", "assembles a portable path but does not bound traversal"), (2, "open $path r", "still requires normalisation and a root check"))
            }
            Self::Channel => {
                taint_flow!("set feed [mypkg::connect upstream]\nset line [gets $feed]\nputs $line"; (0, "mypkg::connect", "a pack source declares CHANNEL with TAINTED; no shipped command returns it"), (1, "gets $feed", "reads from the handle that colour marks"), (2, "$line", "is ordinary tainted text again"))
            }
        }
    }

    /// The registry bit represented by this atom.
    #[must_use]
    pub const fn colour(self) -> TaintColour {
        match self {
            Self::Tainted => TaintColour::TAINTED,
            Self::PathPrefixed => TaintColour::PATH_PREFIXED,
            Self::NonDashPrefixed => TaintColour::NON_DASH_PREFIXED,
            Self::CrlfFree => TaintColour::CRLF_FREE,
            Self::ShellAtom => TaintColour::SHELL_ATOM,
            Self::ListCanonical => TaintColour::LIST_CANONICAL,
            Self::RegexLiteral => TaintColour::REGEX_LITERAL,
            Self::PathNormalised => TaintColour::PATH_NORMALISED,
            Self::PathBounded => TaintColour::PATH_BOUNDED,
            Self::HeaderTokenSafe => TaintColour::HEADER_TOKEN_SAFE,
            Self::HtmlEscaped => TaintColour::HTML_ESCAPED,
            Self::UrlEncoded => TaintColour::URL_ENCODED,
            Self::IpAddress => TaintColour::IP_ADDRESS,
            Self::Port => TaintColour::PORT,
            Self::Fqdn => TaintColour::FQDN,
            Self::PathJoined => TaintColour::PATH_JOINED,
            Self::Channel => TaintColour::CHANNEL,
        }
    }
}

/// Constraint on a setter-form argument — the registry-driven
/// replacement for the hardcoded `SETTER_CONSTRAINTS` table in
/// `tcl_compiler::taint`.
///
/// Attached to a command via
/// [`crate::CommandSpec::setter_constraints`]; the consumer's IRULE3101
/// check reads the table from the registry instead of its 2-entry
/// hardcode.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct SetterConstraint {
    /// Which argument the constraint applies to (0-based after the
    /// command name).
    pub arg_index: u8,
    /// Literal prefix the argument must start with (e.g. `"/"`).
    pub required_prefix: &'static str,
    /// Diagnostic code emitted on violation (e.g. `"IRULE3101"`).
    pub code: DiagCode,
    /// Human-readable explanation for the diagnostic.
    pub message: &'static str,
}

/// The traits that state a taint fact on their own.
pub const TAINT_TRAITS: Traits = Traits::TAINT_SOURCE
    .union(Traits::TAINT_SOURCE_ZERO_ARGS)
    .union(Traits::TAINT_SINK)
    .union(Traits::TAINTS_VAR_WRITES);

/// A row's taint knowledge (issue #1712): its stated completeness, raised to
/// `Partial` where it states a taint fact but no completeness, so a stated
/// source or sink is never read as nothing known.
#[must_use]
pub fn stated_taint_knowledge(
    stated: crate::knowledge::Knowledge<()>,
    states_a_fact: bool,
) -> crate::knowledge::Knowledge<()> {
    match stated {
        crate::knowledge::Knowledge::Unknown if states_a_fact => {
            crate::knowledge::Knowledge::Partial(())
        }
        knowledge => knowledge,
    }
}

/// Namespaces whose commands return attacker-controlled data when
/// invoked under the iRules dialect.
///
/// Keeping the prefix table here means any consumer (LSP feature
/// providers, future native server, alternate diagnostics) sees the
/// same iRules source classification without duplicating the table.
pub const IRULES_TAINT_SOURCE_PREFIXES: &[&str] = &[
    "HTTP::", "URI::", "IP::", "TCP::", "UDP::", "SSL::", "STREAM::",
];

/// Return `true` when invoking `command` with `args` under `dialect`
/// produces attacker-controlled data.
///
/// Sources are identified by:
///
/// * the [`Traits::TAINT_SOURCE`] flag on the matched
///   [`crate::CommandSpec`] (pure trait dispatch — `gets`, `read`,
///   `exec`, `socket`);
/// * the [`Traits::UNNORMALISED_HTTP_GETTER`] flag (registry-driven
///   HTTP getter);
/// * the [`Traits::TAINT_SOURCE`] flag on the matched
///   [`crate::SubCommand`], for subcommand-shaped sources such as
///   `chan gets` / `chan read` / `encoding convertfrom`; and
/// * the registry's taint-source index ([`CommandRegistry::taint_source`])
///   — the iRules namespace getters (`HTTP::path`, `IP::client_addr`, …),
///   each declaring its source colour on its own
///   [`crate::CommandSpec::taint_source`]. The index is global, so an entry
///   counts only where its spec is visible: under `dialect` when one is
///   given, else in `registry`'s own surface.
#[must_use]
pub fn is_taint_source(
    registry: &CommandRegistry,
    command: &str,
    args: &[&str],
    dialect: Option<SurfaceQuery<'_>>,
) -> bool {
    if let Some(spec) = registry.get(command) {
        if spec
            .traits
            .intersects(Traits::TAINT_SOURCE | Traits::UNNORMALISED_HTTP_GETTER)
        {
            return true;
        }
        if spec.traits.contains(Traits::TAINT_SOURCE_ZERO_ARGS) && args.is_empty() {
            return true;
        }
        // Tcl ensemble dispatch accepts a unique prefix (`chan g` ⇒ `gets`,
        // `encoding convertf` ⇒ `convertfrom`), so a source subcommand must be
        // resolved prefix-aware or an abbreviation dodges the classification —
        // a taint-source false negative. Dialect-agnostic:
        // classifying a source in *every* dialect only ever catches more (the
        // safe direction for a security source), matching the prior behaviour.
        if let Some(sub_name) = args.first().copied()
            && let Some(sub) = spec.resolve_subcommand(sub_name)
            && (sub.traits.contains(Traits::TAINT_SOURCE)
                || sub.traits.contains(Traits::TAINT_SOURCE_ZERO_ARGS) && args.len() == 1)
        {
            return true;
        }
    }
    registry.taint_source(command).is_some() && registry.get_for_surface(command, dialect).is_some()
}

/// The taint colour a source `command` (with `args`) stamps on its
/// return value, augmented with derived safety properties, or `None`
/// when the call is not a taint source.
///
/// The base colour comes from
/// the command's own [`crate::CommandSpec::taint_source`] (surfaced
/// dialect-agnostically via [`CommandRegistry::taint_source`]); a
/// trait-detected source with no index entry (`gets`, `read`, …) is plain
/// `TAINTED`. The indexed colour is the getter-form result, so its
/// non-`TAINTED` bits apply only when `args` is empty (the
/// path/IP/port/FQDN getters are keyed on `Arity(0, 0)`).
#[must_use]
pub fn taint_source_colour(
    registry: &CommandRegistry,
    command: &str,
    args: &[&str],
    dialect: Option<SurfaceQuery<'_>>,
) -> Option<TaintColour> {
    if !is_taint_source(registry, command, args, dialect) {
        return None;
    }
    let indexed = registry
        .taint_source(command)
        .unwrap_or(TaintColour::TAINTED);
    // The path/IP/port/FQDN colours describe the getter form only: no
    // operand, or nothing but the command's own flags (`HTTP::path
    // -normalized` still returns a path).
    let only_flags = registry.get(command).is_some_and(|spec| {
        args.iter().all(|arg| {
            spec.options.iter().any(|option| {
                option.name == *arg && matches!(option.value, crate::hover::OptionValue::Flag)
            })
        })
    });
    let base = if args.is_empty() || only_flags {
        indexed
    } else {
        TaintColour::TAINTED
    };
    Some(augment_source_colours(base | TaintColour::TAINTED))
}

/// Whether this invocation writes external input to the named variable.
///
/// This is distinct from [`is_taint_source`]: a Tk widget constructor returns
/// a trusted widget command name, while a registry-declared `VarWrite` option
/// such as `-textvariable` can subsequently be changed by the user.  The
/// compiler asks this generic query only for actual SSA defs, so a constructor
/// without the linked-variable option does not manufacture a tainted value.
#[must_use]
pub fn taints_var_write(
    registry: &CommandRegistry,
    command: &str,
    args: &[&str],
    dialect: Option<SurfaceQuery<'_>>,
    variable: &str,
) -> bool {
    let Some(spec) = registry.get(command) else {
        return false;
    };
    if !spec.traits.contains(Traits::TAINTS_VAR_WRITES) {
        return false;
    }
    let mut index = 0;
    while index < args.len() {
        if args[index] == "--" {
            break;
        }
        let Some(option) = crate::spec::resolve_option_prefix(spec.options, args[index]) else {
            index += 1;
            continue;
        };
        if !option.supports_dialect(dialect, spec.surface) {
            index += 1;
            continue;
        }
        let value_indices = option.value_indices(args, index);
        if option.taints_var_write()
            && value_indices
                .iter()
                .filter_map(|&value_index| args.get(value_index))
                .any(|candidate| {
                    *candidate == variable
                        || (option.value_variable_scope()
                            == Some(crate::hover::VariableScope::Global)
                            && !tcl_syntax::naming::is_absolute(candidate)
                            && tcl_syntax::naming::unroot_rooted_key(variable) == Some(*candidate))
                })
        {
            return true;
        }
        index += 1 + value_indices.len();
    }
    false
}

/// Add the conservative derived properties a source colour implies.
/// A path-prefixed value also proves `NON_DASH_PREFIXED`; an IP / port /
/// FQDN value proves `NON_DASH_PREFIXED`, `CRLF_FREE`, and `SHELL_ATOM`.
#[must_use]
pub fn augment_source_colours(colour: TaintColour) -> TaintColour {
    let mut out = colour;
    if out.contains(TaintColour::PATH_PREFIXED) {
        out |= TaintColour::NON_DASH_PREFIXED;
    }
    if out.intersects(TaintColour::IP_ADDRESS | TaintColour::PORT | TaintColour::FQDN) {
        out |= TaintColour::NON_DASH_PREFIXED | TaintColour::CRLF_FREE | TaintColour::SHELL_ATOM;
    }
    out
}

/// Return `true` when `command` starts with one of the
/// [`IRULES_TAINT_SOURCE_PREFIXES`] namespaces.
///
/// The namespace prefixes are the whole rule. The `Traits::IRULES_DATA_GETTER`
/// half was deleted by the O2 ruling (2026-08-27): no shipped spec and no pack
/// ever set it, so the trait branch could not fire, and the prefix set has
/// always been what actually answered.
#[must_use]
pub fn is_irules_data_getter(command: &str) -> bool {
    IRULES_TAINT_SOURCE_PREFIXES
        .iter()
        .any(|p| command.starts_with(p))
}

/// Return `true` when `command` (with optional subcommand in `args`)
/// is a sanitiser — its return value is a fixed numeric type that
/// cannot carry taint through it.
///
/// Resolved against the actual call
/// ([`CommandSpec::return_type_for_call`](crate::CommandSpec::return_type_for_call)),
/// which is prefix-aware for subcommands (`string le` ⇒ `length`, so a legal
/// abbreviation of a sanitiser is still recognised rather than drawing a
/// spurious T101) and applies per-form return typing. A call shape that hands
/// back attacker-derived text rather than a fixed-width number therefore keeps
/// its taint instead of being laundered by the command's usual int result:
/// `regexp -inline` returns substrings *of the tainted input*, and `regsub`
/// without a `varName` the substituted string.
#[must_use]
pub fn is_sanitiser(registry: &CommandRegistry, command: &str, args: &[&str]) -> bool {
    let Some(spec) = registry.get(command) else {
        return false;
    };
    matches!(
        spec.return_type_for_call(args),
        Some(TclType::Int | TclType::Boolean)
    )
}

/// Single-pass taint-sink classification for a `(command, subcommand)`
/// pair.
///
/// The consumer (`tcl_compiler::taint`) reads this instead of
/// re-deriving sink categories from command-name sets. Carries every
/// sink flag the `_sinks._classify_sink` pass needs in one struct so
/// callers do a single registry lookup.
///
/// `dialect`-filtered: pass the active `SpecSurface`; specs that don't
/// support it are ignored.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TaintSinkInfo {
    /// Dangerous code-execution sink (`eval`, `expr`, `exec`, `uplevel`,
    /// `subst`, `coroprobe`/`coroinject`) — T100. From
    /// [`Traits::TAINT_SINK`] or [`Traits::EVALUATES_CODE`] (the latter
    /// covers commands that evaluate a runtime command reference without
    /// being a fixed-sink builtin, e.g. `coroprobe`/`coroinject`).
    pub is_code_sink: bool,
    /// Output-sink diagnostic code (T101 / IRULE3001 / IRULE3002 /
    /// IRULE3004), if the matched subcommand qualifies.
    pub output_sink: Option<&'static str>,
    /// Whether the output sink is subcommand-qualified — i.e. its label
    /// should read `"<cmd> <sub>"`.
    pub output_sink_is_subcommand_qualified: bool,
    /// Log-injection sink diagnostic code (IRULE3003).
    pub log_sink: Option<&'static str>,
    /// Network-address sink (SSRF) — T104.
    pub is_network_sink: bool,
    /// Subcommands that evaluate code in another interpreter (T105),
    /// empty when none.
    pub interp_eval_subcommands: &'static [&'static str],
}

/// Credential-bearing HTTP header names, compared case-insensitively at the
/// selected header-name operand.
pub const SENSITIVE_HTTP_HEADERS: &[&str] = &[
    "authorization",
    "proxy-authorization",
    "x-api-key",
    "x-auth-token",
    "x-secret",
];

impl crate::ResolvedInvocation<'_, '_> {
    /// Positions of the header name and value in the effective post-head argv.
    #[must_use]
    pub fn header_write_arguments(&self) -> Option<(usize, Option<usize>)> {
        let write = self.selected.form?.header_write?;
        let name = self.semantics.argument_offset + usize::from(write.name);
        let value = self.semantics.argument_offset + usize::from(write.value);
        let count = self.words.arguments().exact_argv_len()?;
        (name < count).then_some((name, (value < count).then_some(value)))
    }
}

/// Query a header write from an already selected command and nominal argv.
#[must_use]
pub fn header_write_arguments(
    registry: &CommandRegistry,
    command: &str,
    args: &[&str],
) -> Option<(usize, Option<usize>)> {
    registry
        .resolve_invocation(command, args, None)?
        .header_write_arguments()
}

/// Classify all taint-sink properties of `command` (with optional
/// `subcommand`) in a single pass, filtered to `dialect`.
///
/// Returns the default (all-clear) [`TaintSinkInfo`] when the command is
/// unknown.
#[must_use]
pub fn classify_taint_sinks(
    registry: &CommandRegistry,
    command: &str,
    subcommand: Option<&str>,
    dialect: Option<SurfaceQuery<'_>>,
) -> TaintSinkInfo {
    let Some(spec) = registry.get(command) else {
        return TaintSinkInfo::default();
    };
    // An empty `dialect` means "no dialect filter" — a `None`-like
    // short-circuit. Only a
    // concrete dialect set gates dialect-specific specs.
    if dialect.is_some() && !spec.supports_dialect(dialect) {
        return TaintSinkInfo::default();
    }

    let mut info = TaintSinkInfo {
        is_code_sink: spec
            .traits
            .intersects(Traits::TAINT_SINK | Traits::EVALUATES_CODE),
        ..TaintSinkInfo::default()
    };

    if let Some(code) = spec.taint_output_sink {
        let subs = spec.taint_output_sink_subcommands;
        // Tcl ensemble dispatch accepts a unique prefix (`HTTP::cookie ins` ⇒
        // `insert`), so the abbreviation is resolved to its canonical
        // subcommand name before the sink-membership test — an exact `contains`
        // let a prefix-abbreviated sink dodge classification.
        // Falls back to the raw word when the subcommand isn't a registered
        // `SubCommand` (nothing to resolve against).
        let canonical = subcommand
            .and_then(|s| spec.resolve_subcommand(s).map(|sub| sub.name))
            .or(subcommand);
        if subs.is_empty() || canonical.is_some_and(|s| subs.contains(&s)) {
            info.output_sink = Some(code);
            info.output_sink_is_subcommand_qualified = !subs.is_empty();
        }
    }
    info.log_sink = spec.taint_log_sink;
    info.is_network_sink = spec.taint_network_sink_args.is_some();
    info.interp_eval_subcommands = spec.taint_interp_eval_subcommands;
    info
}

/// Colour added to a tainted value by `command` (optionally its
/// `subcommand`) — the sanitising-transform query. Subcommand transform
/// takes priority over the command-level one.
///
/// Registry-side counterpart of `runtime.taint_transform_map`.
#[must_use]
pub fn taint_transform(
    registry: &CommandRegistry,
    command: &str,
    subcommand: Option<&str>,
) -> Option<TaintColour> {
    let spec = registry.get(command)?;
    if let Some(sub_name) = subcommand
        && let Some(sub) = spec.resolve_subcommand(sub_name)
        && sub.taint_transform.is_some()
    {
        return sub.taint_transform;
    }
    spec.taint_transform
}

/// A condition on a call's own argument words that must hold before the
/// declaring spec's [`taint_transform`] colour is claimed for that call.
///
/// Most sanitising commands earn their colour unconditionally: `URI::encode`
/// URL-encodes whatever it is handed. A few earn it from the *literal they
/// were given* instead — `string map` rewrites text by a mapping the caller
/// writes, so it launders nothing in general and everything for the one
/// mapping that deletes CR and LF. This closed vocabulary is how such a spec
/// says which calls qualify, keeping the fact in the registry rather than as a
/// command name matched inside the analyser.
///
/// Silence is conservative in the safe direction: a condition whose proof does
/// not go through yields no colour, so a value keeps whatever taint it had.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum TaintTransformCondition {
    /// The call's mapping — its first braced argument word — is a literal
    /// `string map` mapping that provably deletes every CR and LF from
    /// whatever it is applied to. See [`mapping_deletes_crlf`].
    MappingDeletesCrlf,
    /// A string-returning `regsub -all` whose pattern is a literal bracket
    /// class of every ARE metacharacter and whose substitution is `\\&`,
    /// so each metacharacter of the subject comes back backslash-escaped.
    /// See [`regsub_quotes_regex_metacharacters`].
    RegsubQuotesRegexMetacharacters,
    /// The call's mapping is a literal `string map` mapping, and the result
    /// earns each declared colour that mapping proves: `CRLF_FREE` when it
    /// deletes every CR and LF ([`mapping_value_deletes_crlf`]) and
    /// `HTML_ESCAPED` when it escapes every `&`, `<`, `>`, `"` and `'`
    /// ([`mapping_value_escapes_html`]). The colours are proved one by one,
    /// so a mapping that proves neither earns nothing.
    MappingSanitises,
}

/// Selected authored transform and its optional frozen-operand proof.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct SelectedTaintTransform {
    /// Colour guaranteed by the successful selected handler.
    pub colour: TaintColour,
    /// Additional argument-value proof required for that colour.
    pub condition: Option<TaintTransformCondition>,
}

impl SelectedTaintTransform {
    pub(crate) fn for_descriptors(
        command: &crate::CommandSpec,
        subcommand: Option<&crate::SubCommand>,
        inherit_command: bool,
    ) -> Option<Self> {
        if let Some(subcommand) = subcommand
            && let Some(colour) = subcommand.taint_transform
        {
            return Some(Self {
                colour,
                condition: subcommand.taint_transform_when,
            });
        }
        if !inherit_command {
            return None;
        }
        Some(Self {
            colour: command.taint_transform?,
            condition: command.taint_transform_when,
        })
    }

    /// Assess evaluated operands without parsing source spellings as values.
    #[must_use]
    pub fn resolve(
        self,
        arguments: crate::InvocationArguments<'_>,
        offset: usize,
        options: crate::InvocationOptions<'_, '_>,
    ) -> Option<TaintColour> {
        let colour = match self.condition {
            None => self.colour,
            Some(condition) => self.colour & condition.proven_arguments(arguments, offset, options),
        };
        (!colour.is_empty()).then_some(colour)
    }
}

impl TaintTransformCondition {
    /// Validate the selected condition against frozen typed values and native
    /// list rules. Unknown mapping bytes never receive a sanitising property.
    #[must_use]
    pub fn holds_arguments(
        self,
        arguments: crate::InvocationArguments<'_>,
        offset: usize,
        options: crate::InvocationOptions<'_, '_>,
    ) -> bool {
        !self.proven_arguments(arguments, offset, options).is_empty()
    }

    /// The colours this condition proves for the call: every colour for a
    /// condition that holds as a whole, the proved subset for
    /// [`Self::MappingSanitises`], and none when the proof fails.
    #[must_use]
    pub fn proven_arguments(
        self,
        arguments: crate::InvocationArguments<'_>,
        offset: usize,
        options: crate::InvocationOptions<'_, '_>,
    ) -> TaintColour {
        let mapping = || {
            let operands = arguments.slice_from(offset);
            let boundary = options.leading_word_count(operands)?;
            if operands.exact_argv_len() != boundary.checked_add(2) {
                return None;
            }
            Some((
                operands.literal_at(boundary)?,
                arguments.dialect()?.word_values,
            ))
        };
        match self {
            Self::MappingDeletesCrlf => mapping()
                .filter(|(mapping, rules)| mapping_value_deletes_crlf(mapping, *rules))
                .map_or(TaintColour::empty(), |_| TaintColour::all()),
            Self::MappingSanitises => mapping().map_or(TaintColour::empty(), |(mapping, rules)| {
                mapping_value_colours(mapping, rules)
            }),
            Self::RegsubQuotesRegexMetacharacters => {
                let operands = arguments.slice_from(offset);
                let Some(boundary) = options.leading_word_count(operands) else {
                    return TaintColour::empty();
                };
                let Some(len) = operands.exact_argv_len() else {
                    return TaintColour::empty();
                };
                let switches = (0..boundary)
                    .map(|index| operands.literal_at(index))
                    .collect::<Option<Vec<_>>>();
                let (Some(switches), Some(pattern), Some(substitution)) = (
                    switches,
                    operands.literal_at(boundary),
                    operands.literal_at(boundary + 2),
                ) else {
                    return TaintColour::empty();
                };
                if len == boundary + 3
                    && regsub_switches_quote(&switches)
                    && pattern_class_covers_regex_metacharacters(pattern)
                    && substitution == r"\\&"
                {
                    TaintColour::all()
                } else {
                    TaintColour::empty()
                }
            }
        }
    }

    /// Every condition, in declaration order — the closed vocabulary a pack
    /// may name (by variant spelling, as every catalogued enum is named) and
    /// the studio may offer.
    pub const ALL: [Self; 3] = [
        Self::MappingDeletesCrlf,
        Self::RegsubQuotesRegexMetacharacters,
        Self::MappingSanitises,
    ];

    /// Whether this call's argument words (command name excluded) satisfy the
    /// condition.
    #[must_use]
    pub fn holds(self, args: &[&str]) -> bool {
        !self.proven(args).is_empty()
    }

    /// The colours this call's raw argument words (command name excluded)
    /// prove; see [`Self::proven_arguments`].
    #[must_use]
    pub fn proven(self, args: &[&str]) -> TaintColour {
        let whole = |holds: bool| {
            if holds {
                TaintColour::all()
            } else {
                TaintColour::empty()
            }
        };
        match self {
            Self::MappingDeletesCrlf => whole(mapping_deletes_crlf(args)),
            Self::RegsubQuotesRegexMetacharacters => {
                whole(regsub_quotes_regex_metacharacters(args))
            }
            Self::MappingSanitises => braced_mapping(args).map_or(TaintColour::empty(), |inner| {
                mapping_value_colours(inner, tcl_syntax::word_rules::WordValueRules::TCL)
            }),
        }
    }
}

/// Every ARE metacharacter: escaping each one makes any string match only
/// itself, and also defeats `***` directors and embedded `(?…)` options.
const REGEX_METACHARACTERS: &str = r"[]{}()*+?.\^$|";

/// Does this raw `regsub` argument list provably return its subject with every
/// regex metacharacter backslash-escaped?
///
/// The call must be `regsub -all ?-nocase? ?--? PATTERN SUBJECT SUBSPEC` with
/// no `varName` (so the result is the substituted string), a braced pattern
/// that is a plain bracket class containing every ARE metacharacter, and a
/// braced substitution of exactly `\\&` (a backslash, then the match). Only
/// braced words qualify: their value is their inner text verbatim. Any other
/// switch, a range, a negated or named class, or a computed word proves
/// nothing.
#[must_use]
pub fn regsub_quotes_regex_metacharacters(args: &[&str]) -> bool {
    let operands = args.iter().position(|word| !word.starts_with('-'));
    let Some(operands) = operands else {
        return false;
    };
    let (switches, rest) = args.split_at(operands);
    let braced = |word: &str| word.strip_prefix('{')?.strip_suffix('}').map(str::to_owned);
    let [pattern, _subject, substitution] = rest else {
        return false;
    };
    regsub_switches_quote(switches)
        && braced(pattern)
            .is_some_and(|pattern| pattern_class_covers_regex_metacharacters(&pattern))
        && braced(substitution).is_some_and(|substitution| substitution == r"\\&")
}

fn regsub_switches_quote(switches: &[&str]) -> bool {
    switches.contains(&"-all")
        && switches
            .iter()
            .all(|switch| matches!(*switch, "-all" | "-nocase" | "--"))
}

/// Whether an ARE pattern value is one plain bracket expression whose set
/// contains every metacharacter. A leading `]` is literal; `\` followed by a
/// non-alphanumeric is that character; ranges, `^` negation and `[:…:]`,
/// `[.….]`, `[=…=]` forms are refused rather than interpreted.
fn pattern_class_covers_regex_metacharacters(pattern: &str) -> bool {
    let Some(body) = pattern
        .strip_prefix('[')
        .and_then(|rest| rest.strip_suffix(']'))
    else {
        return false;
    };
    let chars: Vec<char> = body.chars().collect();
    if chars.first() == Some(&'^') {
        return false;
    }
    let mut set = std::collections::BTreeSet::new();
    let mut index = 0;
    if chars.first() == Some(&']') {
        set.insert(']');
        index = 1;
    }
    while index < chars.len() {
        let c = chars[index];
        match c {
            ']' => return false,
            '\\' => {
                let Some(&next) = chars.get(index + 1) else {
                    return false;
                };
                if next.is_ascii_alphanumeric() {
                    return false;
                }
                set.insert(next);
                index += 2;
                continue;
            }
            '-' if index + 1 < chars.len() && index > 0 => return false,
            '[' if matches!(chars.get(index + 1), Some(':' | '.' | '=')) => return false,
            _ => {
                set.insert(c);
            }
        }
        index += 1;
    }
    REGEX_METACHARACTERS.chars().all(|meta| set.contains(&meta))
}

/// Does this call's mapping provably delete every CR and LF from whatever it
/// is applied to?
///
/// The call is read as `SUB ?-option ...? MAPPING SUBJECT` — the subcommand
/// word, then any leading options, then exactly two operands. The mapping is
/// the first of those two, found by position rather than by scanning for a
/// braced word: a call whose mapping is dynamic and whose *subject* is braced
/// (`string map $m {…}`) would otherwise be judged on the subject, and a
/// mapping nobody can see cannot prove anything about the result.
///
/// Given Tcl's `string map` semantics (scan left to right; at each position try
/// each key in list order; on a hit emit that key's value and skip the key;
/// otherwise copy one character), the proof is:
///
/// - every mapping *value* is free of CR and LF, so no replacement can put one
///   back, and
/// - `\r` and `\n` are both keys, so a CR or LF that no earlier key consumed
///   still matches one of them and is replaced.
///
/// Together those make a surviving CR or LF impossible: at the position of one,
/// either some key matches — contributing a CR/LF-free value — or the
/// single-character key for that very character matches.
///
/// Only a **braced** mapping qualifies. A braced word's value is its inner text
/// verbatim, so the list read here is the list the command will receive; any
/// other spelling either substitutes (`$m`, `[f]` — unknown to this pass) or
/// takes a round of backslash processing first, and a mapping that cannot be
/// pinned exactly proves nothing.
#[must_use]
pub fn mapping_deletes_crlf(args: &[&str]) -> bool {
    braced_mapping(args).is_some_and(|inner| {
        mapping_value_deletes_crlf(inner, tcl_syntax::word_rules::WordValueRules::TCL)
    })
}

/// The inner text of a `string map` call's braced mapping word, read as
/// `SUB ?-option ...? MAPPING SUBJECT`; see [`mapping_deletes_crlf`].
fn braced_mapping<'a>(args: &[&'a str]) -> Option<&'a str> {
    let [_subcommand, rest @ ..] = args else {
        return None;
    };
    // A braced word never starts with `-`, so the first non-option word is the
    // mapping, and the subject is the only word allowed to follow it.
    let mapping_idx = rest.iter().position(|w| !w.starts_with('-'))?;
    if rest.len() != mapping_idx + 2 {
        return None;
    }
    let inner = rest[mapping_idx]
        .strip_prefix('{')
        .and_then(|w| w.strip_suffix('}'))?;
    // C Tcl folds each backslash-newline in a braced word to one space before
    // the command sees it, which can split an element and shift every later
    // key/value pair; Jim keeps the bytes. Neither reading is the raw text
    // list-parsed here, so a mapping with a continuation proves nothing.
    (!inner.contains("\\\n")).then_some(inner)
}

/// The `string map` colours an evaluated mapping list proves.
#[must_use]
pub fn mapping_value_colours(
    mapping: &str,
    rules: tcl_syntax::word_rules::WordValueRules,
) -> TaintColour {
    let mut colours = TaintColour::empty();
    if mapping_value_deletes_crlf(mapping, rules) {
        colours |= TaintColour::CRLF_FREE;
    }
    if mapping_value_escapes_html(mapping, rules) {
        colours |= TaintColour::HTML_ESCAPED;
    }
    colours
}

/// The characters an HTML text or quoted-attribute context gives meaning.
const HTML_SPECIALS: [char; 5] = ['&', '<', '>', '"', '\''];

/// Prove that `string map` with this mapping leaves no raw `<`, `>`, `"` or
/// `'` and no `&` outside a character reference.
///
/// Like [`mapping_value_deletes_crlf`], the proof rests on `string map`'s
/// single left-to-right pass, which never rescans its own output:
///
/// - every *value* is safe: it has no `<`, `>`, `"` or `'`, and each `&` in it
///   begins a reference `&NAME;` (`NAME` letters, digits or `#`), so no
///   replacement emits markup, and
/// - each of the five characters is a single-character key, so one that no
///   earlier key consumed still matches its own key and is replaced.
///
/// A subject character is copied only when no key matches at its position, so
/// no special survives. CR and LF are untouched: `HTML_ESCAPED` does not imply
/// `CRLF_FREE`.
#[must_use]
pub fn mapping_value_escapes_html(
    mapping: &str,
    rules: tcl_syntax::word_rules::WordValueRules,
) -> bool {
    let Ok(elements) = rules.split_list(mapping) else {
        return false;
    };
    if elements.len() < 2 || elements.len() % 2 != 0 {
        return false;
    }
    let pairs = elements.as_chunks::<2>().0;
    pairs.iter().all(|kv| html_safe_value(&kv[1]))
        && HTML_SPECIALS.iter().all(|special| {
            pairs
                .iter()
                .any(|kv| kv[0].chars().eq(std::iter::once(*special)))
        })
}

fn html_safe_value(value: &str) -> bool {
    let mut rest = value;
    while let Some(index) = rest.find(|c| HTML_SPECIALS.contains(&c)) {
        let tail = &rest[index..];
        if !tail.starts_with('&') {
            return false;
        }
        let name_len = tail[1..]
            .find(|c: char| !(c.is_ascii_alphanumeric() || c == '#'))
            .unwrap_or(tail.len() - 1);
        if name_len == 0 || !tail[1 + name_len..].starts_with(';') {
            return false;
        }
        rest = &tail[2 + name_len..];
    }
    true
}

/// Prove CR/LF removal from the actual evaluated mapping list value.
#[must_use]
pub fn mapping_value_deletes_crlf(
    mapping: &str,
    rules: tcl_syntax::word_rules::WordValueRules,
) -> bool {
    let Ok(elements) = rules.split_list(mapping) else {
        return false;
    };
    if elements.len() < 2 || elements.len() % 2 != 0 {
        return false;
    }
    let pairs = elements.as_chunks::<2>().0;
    let has_crlf = |s: &str| s.contains('\r') || s.contains('\n');
    pairs.iter().all(|kv| !has_crlf(&kv[1]))
        && ["\r", "\n"]
            .iter()
            .all(|c| pairs.iter().any(|kv| kv[0] == *c))
}

/// Colour added to a tainted value by this *call* of `command` — the
/// args-aware form of [`taint_transform`].
///
/// `args` are the call's raw argument words, command name excluded. The
/// subcommand is resolved from `args[0]` (prefix-aware, so an unambiguous
/// abbreviation still resolves) and its transform takes priority over the
/// command-level
/// one, exactly as in [`taint_transform`]. The difference is the condition: a
/// declaration carrying a [`TaintTransformCondition`] only colours the result
/// on the calls that satisfy it, so a command whose sanitising effect depends
/// on the literal it was handed (`string map`) proves its colour where it is
/// earned and nothing elsewhere.
#[must_use]
pub fn taint_transform_for_call(
    registry: &CommandRegistry,
    command: &str,
    args: &[&str],
) -> Option<TaintColour> {
    let spec = registry.get(command)?;
    if let Some(sub) = args.first().and_then(|w| spec.resolve_subcommand(w))
        && let Some(colour) = sub.taint_transform
    {
        return proved_transform(colour, sub.taint_transform_when, args);
    }
    proved_transform(spec.taint_transform?, spec.taint_transform_when, args)
}

fn proved_transform(
    colour: TaintColour,
    when: Option<TaintTransformCondition>,
    args: &[&str],
) -> Option<TaintColour> {
    let colour = when.map_or(colour, |when| colour & when.proven(args));
    (!colour.is_empty()).then_some(colour)
}

/// Colour whose presence on the input means `command`/`subcommand`
/// would double-encode the value (T106). Subcommand takes priority.
///
/// Registry-side counterpart of `runtime.taint_double_encode_map`.
#[must_use]
pub fn taint_double_encode_colour(
    registry: &CommandRegistry,
    command: &str,
    subcommand: Option<&str>,
) -> Option<TaintColour> {
    let spec = registry.get(command)?;
    if let Some(sub_name) = subcommand
        && let Some(sub) = spec.resolve_subcommand(sub_name)
        && sub.taint_double_encode_colour.is_some()
    {
        return sub.taint_double_encode_colour;
    }
    spec.taint_double_encode_colour
}

/// A call shape in which a command reads some of its own argument words as
/// numbers — the T100 numeric-coercion hazard outside `expr`.
///
/// A tainted operand of a braced `expr` is flagged because Tcl's numeric
/// reading of it (`0x10` is 16, ` 16 ` is 16, a non-number raises) can subvert
/// the decision taken on it. A command whose option switches it into reading
/// its operands as numbers carries the same hazard, but only for the calls
/// that pass that option, and only on the releases that have it. This closed
/// vocabulary is how a spec says which words those are, keeping the fact in
/// the registry rather than as a command name matched inside the analyser.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum TaintNumericCoercion {
    /// With `-integer` among the call's leading options, and available on the
    /// active surface, the subject (the first word after the options) and, in
    /// the inline `pattern body ...` form, every pattern word are read with
    /// `Tcl_GetWideIntFromObj` — `switch -integer` (TIP 730, Tcl 9.1).
    IntegerModeOperands,
}

impl TaintNumericCoercion {
    /// Every shape, in declaration order — the closed vocabulary a pack may
    /// name (by variant spelling, as every catalogued enum is named) and the
    /// studio may offer.
    pub const ALL: [Self; 1] = [Self::IntegerModeOperands];

    /// The option whose presence makes a call coerce.
    #[must_use]
    pub const fn option(self) -> &'static str {
        match self {
            Self::IntegerModeOperands => "-integer",
        }
    }

    /// The indices into `args` (command name excluded) of the words this call
    /// reads as numbers on `dialect`; empty when the call does not coerce.
    #[must_use]
    pub fn coerced_args(
        self,
        spec: &crate::CommandSpec,
        args: &[&str],
        dialect: Option<SurfaceQuery<'_>>,
    ) -> Vec<usize> {
        match self {
            Self::IntegerModeOperands => integer_mode_operands(spec, args, dialect),
        }
    }
}

/// [`TaintNumericCoercion::IntegerModeOperands`], read off the spec's
/// validated case-list invocation: option values (`-matchvar -integer`),
/// `--`, a second mode option and `-nocase` all resolve there exactly as C
/// resolves them, and an option absent from `dialect` makes the call invalid
/// rather than coercing.
fn integer_mode_operands(
    spec: &crate::CommandSpec,
    args: &[&str],
    dialect: Option<SurfaceQuery<'_>>,
) -> Vec<usize> {
    let option = TaintNumericCoercion::IntegerModeOperands.option();
    let Some(case) = spec.case_list else {
        return Vec::new();
    };
    let Some(call) = case.invocation(args, &spec.option_specs(dialect), dialect) else {
        return Vec::new();
    };
    let Some(subject) = call
        .subject_index
        .filter(|_| call.special_option == Some(option))
    else {
        return Vec::new();
    };
    let mut coerced = vec![subject];
    // A braced clause list's patterns are literal; inline patterns are words.
    if let Some(start) = call.inline_clause_start {
        coerced.extend((start..args.len()).step_by(2));
    }
    coerced
}

/// Colour that suppresses the T100 dangerous-sink warning for
/// `command` (e.g. `SHELL_ATOM` for `exec`).
///
/// Registry-side counterpart of `runtime.taint_sink_safe_colours`.
#[must_use]
pub fn taint_sink_safe_colour(registry: &CommandRegistry, command: &str) -> Option<TaintColour> {
    registry.get(command)?.taint_sink_safe_colour
}

/// Setter-form constraints declared on `command` (IRULE3101) — read by
/// `tcl_compiler::taint::find_setter_constraint_warnings` straight from
/// the spec (`HTTP::uri` / `HTTP::path` declare the `/`-prefix rule), so
/// the constraint table is owned by the registry. Empty slice when none.
#[must_use]
pub fn setter_constraints(
    registry: &CommandRegistry,
    command: &str,
) -> &'static [SetterConstraint] {
    registry.get(command).map_or(&[], |s| s.setter_constraints)
}

/// A [`crate::CommandSpec::taint_validator`]: the validated argument and the
/// colours a true result proves of it.
pub type TaintValidator = fn(&[&str]) -> Option<(usize, TaintColour)>;

/// The colours a passing validator proves of a value made only of letters,
/// digits and underscores: one shell word, no CR or LF, no leading `-`.
pub const VALIDATED_ATOM: TaintColour = TaintColour::SHELL_ATOM
    .union(TaintColour::CRLF_FREE)
    .union(TaintColour::NON_DASH_PREFIXED);

/// `string is CLASS ?-strict? ?-failindex var? string` validates `string`
/// only for `digit` and `alnum` with `-strict`: without it the empty string
/// passes, and `integer`, `wordchar` and the rest admit a sign, white space,
/// a newline or punctuation (tclsh 8.6.18 and 9.1.0).
#[must_use]
pub fn string_is_validator(args: &[&str]) -> Option<(usize, TaintColour)> {
    let (&"is", rest) = args.split_first()? else {
        return None;
    };
    let (&class, rest) = rest.split_first()?;
    if !matches!(class, "digit" | "alnum") || rest.is_empty() {
        return None;
    }
    let (switches, _) = rest.split_at(rest.len() - 1);
    let mut strict = false;
    let mut words = switches.iter();
    while let Some(&word) = words.next() {
        match word {
            "-strict" => strict = true,
            "-failindex" => {
                words.next()?;
            }
            _ => return None,
        }
    }
    strict.then_some((args.len() - 1, VALIDATED_ATOM))
}

/// `regexp ?-nocase? ?--? {^[CLASS]+$} string` validates `string` when the
/// braced pattern is one bracket class of letters, digits and underscores,
/// repeated and anchored at both ends. With no `-line` or `-lineanchor`,
/// `$` matches only at the end of the string, so no newline passes.
#[must_use]
pub fn regexp_validator(args: &[&str]) -> Option<(usize, TaintColour)> {
    let mut index = 0;
    while let Some(&word) = args.get(index) {
        match word {
            "-nocase" => index += 1,
            "--" => {
                index += 1;
                break;
            }
            _ if word.starts_with('-') => return None,
            _ => break,
        }
    }
    let pattern = args.get(index)?.strip_prefix('{')?.strip_suffix('}')?;
    let class = pattern.strip_prefix("^[")?.strip_suffix("]+$")?;
    let mut chars = class.chars().peekable();
    let mut any = false;
    while let Some(first) = chars.next() {
        if !(first.is_ascii_alphanumeric() || first == '_') {
            return None;
        }
        if chars.peek() == Some(&'-') {
            chars.next();
            let last = chars.next()?;
            let same_kind = (first.is_ascii_lowercase() && last.is_ascii_lowercase())
                || (first.is_ascii_uppercase() && last.is_ascii_uppercase())
                || (first.is_ascii_digit() && last.is_ascii_digit());
            if !same_kind || last < first {
                return None;
            }
        }
        any = true;
    }
    // The validated word is the one after the pattern; match variables follow.
    (any && args.len() > index + 1).then_some((index + 1, VALIDATED_ATOM))
}

#[cfg(test)]
mod tests {
    use tcl_dialect::model::{Family, SurfaceQuery};

    /// A row that states a taint fact is never read as nothing known; a
    /// stated completeness stands; a row that states neither claims nothing
    /// (issue #1712).
    #[test]
    fn taint_knowledge_is_at_least_partial_where_a_fact_is_stated() {
        use crate::knowledge::{Knowledge, KnowledgeLevel};
        use crate::spec::CommandSpec;
        let bare = CommandSpec {
            name: "probe",
            ..CommandSpec::DEFAULT
        };
        assert!(bare.taint_knowledge().is_unknown());
        let source = CommandSpec {
            taint_source: Some(super::TaintColour::TAINTED),
            ..bare.clone()
        };
        assert_eq!(source.taint_knowledge().level(), KnowledgeLevel::Partial);
        let closed = CommandSpec {
            taint: Knowledge::Complete((), tcl_dialect::model::SpecSurface::ALL_TCL),
            ..bare.clone()
        };
        assert_eq!(closed.taint_knowledge().level(), KnowledgeLevel::Complete);
        let sub = crate::spec::SubCommand {
            name: "sub",
            ..crate::spec::SubCommand::DEFAULT
        };
        assert_eq!(
            sub.taint_knowledge(&source).level(),
            KnowledgeLevel::Partial,
            "a subcommand that states nothing inherits its command's"
        );
    }

    use super::*;

    #[test]
    fn colour_atoms_cover_the_canonical_bitflags_domain() {
        let atoms = TaintColourAtom::ALL
            .into_iter()
            .fold(TaintColour::empty(), |bits, atom| bits | atom.colour());
        assert_eq!(atoms, TaintColour::all());
    }

    #[test]
    fn gets_is_a_taint_source() {
        let registry = CommandRegistry::build_default();
        assert!(is_taint_source(&registry, "gets", &["stdin"], None));
    }

    #[test]
    fn chan_gets_is_a_taint_source() {
        let registry = CommandRegistry::build_default();
        assert!(is_taint_source(&registry, "chan", &["gets", "stdin"], None));
    }

    #[test]
    fn chan_configure_is_not_a_taint_source() {
        let registry = CommandRegistry::build_default();
        assert!(!is_taint_source(
            &registry,
            "chan",
            &["configure", "$ch"],
            None
        ));
    }

    #[test]
    fn http_uri_is_an_irules_source() {
        let mut registry = CommandRegistry::build_default();
        registry.load_irules();
        assert!(is_taint_source(
            &registry,
            "HTTP::uri",
            &[],
            Some(SurfaceQuery::any_release(Family::F5Irules))
        ));
    }

    #[test]
    fn http_uri_is_a_source_only_where_its_spec_is_loaded() {
        // The iRules getters' index is global, so a getter counts only where
        // its own spec is visible: not under plain Tcl, where `HTTP::uri` is
        // an unknown command, and in a registry that loaded the iRules set.
        let registry = CommandRegistry::build_default();
        assert!(!is_taint_source(&registry, "HTTP::uri", &[], None));
        assert!(is_taint_source(&irules_registry(), "HTTP::uri", &[], None));
    }

    fn irules_registry() -> CommandRegistry {
        let mut registry = CommandRegistry::build_default();
        registry.load_irules();
        registry
    }

    #[test]
    fn http_path_source_colour_is_path_prefixed() {
        // The getter form carries `PATH_PREFIXED`, augmented to
        // `NON_DASH_PREFIXED` — the option-injection-safe colour set.
        let registry = irules_registry();
        let colour = taint_source_colour(&registry, "HTTP::path", &[], None).unwrap();
        assert!(colour.contains(TaintColour::TAINTED));
        assert!(colour.contains(TaintColour::PATH_PREFIXED));
        assert!(colour.contains(TaintColour::NON_DASH_PREFIXED));
    }

    #[test]
    fn a_getter_called_with_only_its_own_flags_keeps_its_colour() {
        // The flag list is the iRules spec's own, so the iRules commands are loaded.
        let mut registry = CommandRegistry::build_default();
        registry.load_irules();
        let flagged = taint_source_colour(&registry, "HTTP::path", &["-normalized"], None).unwrap();
        assert!(flagged.contains(TaintColour::TAINTED | TaintColour::PATH_PREFIXED));
        // An operand that is not one of the command's flags is not the getter form.
        let other = taint_source_colour(&registry, "HTTP::header", &["host"], None).unwrap();
        assert_eq!(other, TaintColour::TAINTED);
    }

    #[test]
    fn ip_and_port_source_colours_are_augmented() {
        // IP / port getters prove NON_DASH_PREFIXED + CRLF_FREE +
        // SHELL_ATOM on top of their IP_ADDRESS / PORT colour.
        let registry = irules_registry();
        let ip = taint_source_colour(&registry, "IP::client_addr", &[], None).unwrap();
        assert!(
            ip.contains(TaintColour::IP_ADDRESS | TaintColour::CRLF_FREE | TaintColour::SHELL_ATOM)
        );
        let port = taint_source_colour(&registry, "TCP::remote_port", &[], None).unwrap();
        assert!(port.contains(TaintColour::PORT | TaintColour::NON_DASH_PREFIXED));
    }

    #[test]
    fn plain_irules_source_is_bare_tainted() {
        // A prefix-matched getter without a special colour is plain
        // TAINTED — no mitigating colours.
        let registry = irules_registry();
        let colour = taint_source_colour(&registry, "HTTP::header", &["host"], None).unwrap();
        assert_eq!(colour, TaintColour::TAINTED);
    }

    #[test]
    fn non_source_has_no_source_colour() {
        let registry = CommandRegistry::build_default();
        assert!(taint_source_colour(&registry, "string", &["length", "$x"], None).is_none());
    }

    /// `string map` earns `CRLF_FREE` only from a mapping that provably
    /// deletes both characters, and only when that mapping is a braced
    /// literal this pass can read.
    #[test]
    fn string_map_claims_crlf_free_only_for_a_crlf_deleting_mapping() {
        let registry = CommandRegistry::build_default();
        let colour = |args: &[&str]| taint_transform_for_call(&registry, "string", args);
        let crlf = r#"{"\n" "" "\r" ""}"#;
        assert_eq!(
            colour(&["map", crlf, "$x"]),
            Some(TaintColour::CRLF_FREE),
            "the CR/LF-deleting mapping proves the colour",
        );
        assert_eq!(
            colour(&["map", "-nocase", crlf, "$x"]),
            Some(TaintColour::CRLF_FREE),
            "-nocase only widens what the keys match",
        );
        // Reordered pairs and extra pairs still prove it, as long as no value
        // reintroduces a CR or LF.
        assert_eq!(
            colour(&["map", r#"{"\r" "" "\n" "" & "&amp;"}"#, "$x"]),
            Some(TaintColour::CRLF_FREE),
        );
        for refuted in [
            "{a b}",
            r#"{"\n" ""}"#,
            r#"{"\r" ""}"#,
            // A value that puts a newline back.
            r#"{"\n" "" "\r" "x
y"}"#,
            // Odd length is not a mapping at all.
            r#"{"\n" "" "\r"}"#,
            // Not a braced literal: the mapping is unknown here.
            "$m",
            "[crlf_map]",
        ] {
            assert_eq!(
                colour(&["map", refuted, "$x"]),
                None,
                "{refuted} must prove nothing",
            );
        }
        // The mapping is read by position, so a dynamic mapping over a braced
        // *subject* proves nothing — the braced word there is the text being
        // rewritten, and the rewriting is what nobody can see.
        //
        // tclsh 8.6.18 and 9.0.4: `set m [list X "a\nb"]; string map $m
        // {"\n" "" "\r" "" X}` yields a string containing a newline.
        assert_eq!(colour(&["map", "$m", crlf]), None);
        assert_eq!(colour(&["map", "-nocase", "$m", crlf]), None);
        // Nor does a call whose shape is not `?-nocase? mapping string`.
        assert_eq!(colour(&["map", crlf]), None, "no subject word");
        assert_eq!(colour(&["map", crlf, "$x", "extra"]), None, "extra word");
        // Another `string` subcommand carries no transform at all.
        assert_eq!(colour(&["range", "$x", "0", "5"]), None);
    }

    #[test]
    fn string_length_is_a_sanitiser() {
        let registry = CommandRegistry::build_default();
        assert!(is_sanitiser(&registry, "string", &["length", "$x"]));
    }

    /// A call shape that hands back attacker-derived text is not a sanitiser,
    /// even though the command's usual result is an int.
    /// `regexp -inline` returns substrings *of the tainted input*, and
    /// `regsub` without a `varName` the substituted string; treating either as
    /// a fixed numeric result laundered the taint out of the flow.
    #[test]
    fn per_form_results_that_carry_text_are_not_sanitisers() {
        let registry = CommandRegistry::build_default();
        assert!(
            is_sanitiser(&registry, "regexp", &["{a}", "$x"]),
            "a bare regexp really does return a 0/1 match flag"
        );
        assert!(!is_sanitiser(
            &registry,
            "regexp",
            &["-inline", "{a}", "$x"]
        ));
        assert!(!is_sanitiser(&registry, "lsearch", &["-inline", "$l", "a"]));
        assert!(!is_sanitiser(
            &registry,
            "regsub",
            &["-all", "a", "$x", "b"]
        ));
        assert!(
            is_sanitiser(&registry, "regsub", &["-all", "a", "$x", "b", "out"]),
            "the varName form really does return a replacement count"
        );
    }

    /// `encoding convertfrom` is now driven by a `Traits::TAINT_SOURCE`
    /// flag on the matched `SubCommand` — no command-name pattern.
    #[test]
    fn encoding_convertfrom_is_a_taint_source() {
        let registry = CommandRegistry::build_default();
        assert!(is_taint_source(
            &registry,
            "encoding",
            &["convertfrom", "utf-8", "$bytes"],
            None,
        ));
    }

    /// Other `encoding` subcommands stay clean — proves the new
    /// dispatch is per-subcommand and does not over-match.
    #[test]
    fn encoding_system_is_not_a_taint_source() {
        let registry = CommandRegistry::build_default();
        assert!(!is_taint_source(&registry, "encoding", &["system"], None,));
    }

    /// `SubCommand::DEFAULT` carries no traits; this guards against
    /// accidental drift if the field grows defaults later.
    #[test]
    fn subcommand_default_traits_are_empty() {
        use crate::spec::SubCommand;
        assert!(SubCommand::DEFAULT.traits.is_empty());
    }

    /// The taint/security fields default to clear, so a
    /// spec that doesn't opt in is never misclassified.
    #[test]
    fn default_spec_has_no_taint_metadata() {
        use crate::spec::{CommandSpec, SubCommand};
        let c = CommandSpec::DEFAULT;
        assert!(c.taint_source.is_none());
        assert!(c.taint_output_sink.is_none());
        assert!(c.taint_log_sink.is_none());
        assert!(c.taint_network_sink_args.is_none());
        assert!(c.taint_transform.is_none());
        assert!(c.taint_double_encode_colour.is_none());
        assert!(c.taint_sink_safe_colour.is_none());
        assert!(c.taint_sink_gate.is_none());
        assert_eq!(c.credential_options.len(), 0);
        assert_eq!(c.sensitive_headers.len(), 0);
        assert_eq!(c.setter_constraints.len(), 0);
        assert_eq!(c.taint_interp_eval_subcommands.len(), 0);
        assert_eq!(c.taint_output_sink_subcommands.len(), 0);

        let s = SubCommand::DEFAULT;
        assert!(s.taint_transform.is_none());
        assert!(s.taint_double_encode_colour.is_none());
        assert!(s.taint_output_sink.is_none());
        assert!(s.credential_arg.is_none());
        assert_eq!(s.sensitive_headers.len(), 0);
    }

    /// `classify_taint_sinks` returns the all-clear default for an
    /// unknown command rather than panicking.
    #[test]
    fn classify_unknown_command_is_clear() {
        let registry = CommandRegistry::build_default();
        let info = classify_taint_sinks(&registry, "no_such_cmd", None, None);
        assert_eq!(info, TaintSinkInfo::default());
        assert!(!info.is_code_sink);
        assert!(info.output_sink.is_none());
    }

    /// `exec` suppresses T100 on a `SHELL_ATOM` value,
    /// `eval`/`uplevel` on `LIST_CANONICAL`.
    #[test]
    fn sink_safe_colours_are_populated() {
        let registry = CommandRegistry::build_default();
        assert_eq!(
            taint_sink_safe_colour(&registry, "exec"),
            Some(TaintColour::SHELL_ATOM)
        );
        assert_eq!(
            taint_sink_safe_colour(&registry, "eval"),
            Some(TaintColour::LIST_CANONICAL)
        );
        assert_eq!(
            taint_sink_safe_colour(&registry, "uplevel"),
            Some(TaintColour::LIST_CANONICAL)
        );
    }

    /// `puts` is a T101 output sink; `socket` /
    /// `http::geturl` are network sinks; `interp` carries the T105
    /// interp-eval subcommands.
    #[test]
    fn sink_classification_is_populated() {
        let registry = CommandRegistry::build_default();
        let puts = classify_taint_sinks(&registry, "puts", None, None);
        assert_eq!(puts.output_sink, Some("T101"));
        assert!(!puts.output_sink_is_subcommand_qualified);

        let socket = classify_taint_sinks(&registry, "socket", None, None);
        assert!(socket.is_network_sink);

        let geturl = classify_taint_sinks(&registry, "http::geturl", None, None);
        assert!(geturl.is_network_sink);
        assert_eq!(
            registry.get("http::geturl").unwrap().credential_options,
            &["-headers"]
        );

        let interp = classify_taint_sinks(&registry, "interp", Some("eval"), None);
        assert_eq!(interp.interp_eval_subcommands, &["eval", "invokehidden"]);
    }

    /// The sanitising transforms (`URI::encode`,
    /// `file join`/`file normalize`) resolve through the accessors,
    /// command- and subcommand-level.
    #[test]
    fn transforms_are_populated() {
        let mut registry = CommandRegistry::build_default();
        registry.load_irules();
        assert_eq!(
            taint_transform(&registry, "URI::encode", None),
            Some(TaintColour::URL_ENCODED.union(TaintColour::CRLF_FREE))
        );
        assert_eq!(
            taint_transform_for_call(
                &registry,
                "string",
                &["map", r#"{& &amp; < &lt; > &gt; {"} &quot; ' &#39;}"#, "$x"],
            ),
            Some(TaintColour::HTML_ESCAPED)
        );
        assert_eq!(
            taint_transform_for_call(&registry, "string", &["map", r"{\r {} \n {}}", "$x"]),
            Some(TaintColour::CRLF_FREE)
        );
        assert_eq!(
            taint_transform_for_call(
                &registry,
                "string",
                &[
                    "map",
                    r#"{\r {} \n {} & &amp; < &lt; > &gt; {"} &quot; ' &#39;}"#,
                    "$x"
                ],
            ),
            Some(TaintColour::CRLF_FREE.union(TaintColour::HTML_ESCAPED))
        );
        // Tcl folds `\<newline>` in a braced word to one space, shifting the
        // pairs: this mapping turns `&amp;svg/onload=alert()&lt;` back into
        // `<svg/onload=alert()>` (tclsh 8.4 and 9.1), so it proves nothing.
        let shifted = "{0\\\n1 2 & &amp; < &lt; > &gt; {\"} &quot; ' &#39; 3\\\n4 5}";
        assert_eq!(
            taint_transform_for_call(&registry, "string", &["map", shifted, "$x"]),
            None
        );
        for partial in [
            "{< &lt; > &gt;}",
            r#"{& & < &lt; > &gt; {"} &quot; ' &#39;}"#,
            r#"{& &amp < &lt; > &gt; {"} &quot; ' &#39;}"#,
            r#"{& &amp; < <b> > &gt; {"} &quot; ' &#39;}"#,
        ] {
            assert_eq!(
                taint_transform_for_call(&registry, "string", &["map", partial, "$x"]),
                None,
                "{partial}"
            );
        }
        assert_eq!(
            taint_transform(&registry, "file", Some("join")),
            Some(TaintColour::PATH_JOINED)
        );
        assert_eq!(
            taint_transform(&registry, "file", Some("normalize")),
            Some(TaintColour::PATH_NORMALISED)
        );
    }

    /// `HTTP::cookie insert` is an IRULE3002 sink but
    /// `HTTP::cookie domain` is not (subcommand-qualified).
    #[test]
    fn cookie_output_sink_is_subcommand_qualified() {
        let mut registry = CommandRegistry::build_default();
        registry.load_irules();
        let dialect = Some(SurfaceQuery::any_release(Family::F5Irules));
        let insert = classify_taint_sinks(&registry, "HTTP::cookie", Some("insert"), dialect);
        assert_eq!(insert.output_sink, Some("IRULE3002"));
        assert!(insert.output_sink_is_subcommand_qualified);

        let domain = classify_taint_sinks(&registry, "HTTP::cookie", Some("domain"), dialect);
        assert_eq!(domain.output_sink, None);
    }

    /// a unique-prefix abbreviation of a sink subcommand
    /// (`HTTP::cookie ins` ⇒ `insert`) must still be classified as the
    /// IRULE3002 sink — an exact `contains` let it dodge the check.
    #[test]
    fn cookie_output_sink_matches_prefix_abbreviation() {
        let mut registry = CommandRegistry::build_default();
        registry.load_irules();
        let dialect = Some(SurfaceQuery::any_release(Family::F5Irules));
        for abbr in ["ins", "inse", "insert", "rep", "replace"] {
            let info = classify_taint_sinks(&registry, "HTTP::cookie", Some(abbr), dialect);
            assert_eq!(
                info.output_sink,
                Some("IRULE3002"),
                "`HTTP::cookie {abbr}` should resolve to a sink",
            );
        }
        // A non-sink subcommand (and its abbreviation) still isn't a sink.
        let dom = classify_taint_sinks(&registry, "HTTP::cookie", Some("dom"), dialect);
        assert_eq!(dom.output_sink, None);
    }

    /// The registry-driven setter-constraint table is
    /// populated for `HTTP::uri` / `HTTP::path`.
    #[test]
    fn setter_constraints_are_populated() {
        let mut registry = CommandRegistry::build_default();
        registry.load_irules();
        let uri = setter_constraints(&registry, "HTTP::uri");
        assert_eq!(uri.len(), 1);
        assert_eq!(uri[0].required_prefix, "/");
        assert_eq!(uri[0].code.as_str(), "IRULE3101");
        assert_eq!(setter_constraints(&registry, "HTTP::path").len(), 1);
    }

    fn switch_coerced(release: Option<&str>, args: &[&str]) -> Vec<usize> {
        let registry = CommandRegistry::build_default();
        let profile =
            release.map(|name| tcl_dialect::DialectProfile::find(name).expect("catalogue profile"));
        let spec = registry.get("switch").expect("switch in registry");
        spec.taint_numeric_coercion
            .expect("switch declares its numeric coercion")
            .coerced_args(
                spec,
                args,
                profile.map(tcl_dialect::DialectProfile::surface_query),
            )
    }

    #[test]
    fn switch_integer_coerces_the_subject_and_inline_patterns_on_tcl91() {
        let v91 = Some("tcl9.1");
        assert_eq!(switch_coerced(v91, &["-integer", "$x", "1 a"]), [1]);
        assert_eq!(switch_coerced(v91, &["-int", "--", "$x", "1 a"]), [2]);
        // Inline form: the patterns are read as integers too, bodies are not.
        assert_eq!(
            switch_coerced(v91, &["-integer", "--", "$x", "$p", "a", "default", "b"]),
            [2, 3, 5]
        );
        // An unknown surface widens rather than hides the hazard.
        assert_eq!(switch_coerced(None, &["-integer", "$x", "1 a"]), [1]);
    }

    #[test]
    fn switch_without_a_live_integer_option_coerces_nothing() {
        let v91 = Some("tcl9.1");
        // String modes compare text.
        assert_eq!(switch_coerced(v91, &["-glob", "$x", "1 a"]).len(), 0);
        assert_eq!(switch_coerced(v91, &["$x", "1 a"]).len(), 0);
        // `-i` is ambiguous between `-indexvar` and `-integer` on 9.1.
        assert_eq!(switch_coerced(v91, &["-i", "$x", "1 a"]).len(), 0);
        // C reserves the last two words: `-integer` here is the subject.
        assert_eq!(switch_coerced(v91, &["-integer", "1 a"]).len(), 0);
        assert_eq!(switch_coerced(v91, &["--", "-integer", "1 a"]).len(), 0);
        // An option's value is not an option: this is a regexp switch.
        assert_eq!(
            switch_coerced(
                v91,
                &["-matchvar", "-integer", "-regexp", "--", "$x", "1 a"]
            )
            .len(),
            0
        );
        // C rejects these before reading any operand.
        for args in [
            &["-integer", "-regexp", "$x", "1 a"][..],
            &["-integer", "-nocase", "$x", "1 a"][..],
        ] {
            assert!(switch_coerced(v91, args).is_empty(), "{args:?}");
        }
        // Before 9.1 the option does not exist, so the call fails instead.
        for release in ["tcl8.6", "tcl9.0"] {
            assert!(
                switch_coerced(Some(release), &["-integer", "$x", "1 a"]).is_empty(),
                "{release}"
            );
        }
    }
}
