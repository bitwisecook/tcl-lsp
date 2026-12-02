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

//! Original Jim info parsing and reporting, using the installed Jim descriptors.

use crate::SubCommand;

type MemberTable = (Box<[&'static str]>, &'static [SubCommand]);

fn members() -> Option<&'static MemberTable> {
    static TABLE: std::sync::OnceLock<MemberTable> = std::sync::OnceLock::new();
    if let Some(table) = TABLE.get() {
        return Some(table);
    }
    let members = crate::try_installed()?.native_hook("info", |hooks| hooks.native_jim_info)?;
    Some(TABLE.get_or_init(|| {
        let names: Box<[_]> = members.iter().map(|member| member.name).collect();
        (names, members)
    }))
}

/// [`InvocationDialect`](tcl_native_model::InvocationDialect) selectors for this module's types. The types
/// live in the registry core, so the selectors are an extension trait.
pub trait JimInfoDialect {
    /// The stock Jim info table selected by its independently retained string
    /// recipe. This readonly table grants no installed command, native lookup
    /// cache, successful handler, helper execution or compiler preparation.
    /// C and unavailable/foreign Jim issuers keep their existing table owner.
    #[must_use]
    fn native_jim_info_member_names(self) -> Option<&'static [&'static str]>;

    /// Select Jim's original subcommand parser and reporting recipe. This does
    /// not issue its physical lookup cache or select any current helper command.
    #[must_use]
    fn native_jim_info_protocol(self) -> Option<NativeJimInfoProtocol>;
}

impl JimInfoDialect for tcl_native_model::InvocationDialect {
    fn native_jim_info_member_names(self) -> Option<&'static [&'static str]> {
        use tcl_syntax::native_string::NativeStringProtocol;
        if self.native_string_protocol() != Some(NativeStringProtocol::Jim084) {
            return None;
        }
        let (names, _) = members()?;
        Some(names)
    }

    fn native_jim_info_protocol(self) -> Option<NativeJimInfoProtocol> {
        Some(NativeJimInfoProtocol(
            self.native_jim_info_member_names()?,
            self.native_usage_protocol()?,
            members()?.1,
        ))
    }
}

/// Independently selected Jim info parser, with no object-cache authority.
#[derive(Clone, Copy, Debug)]
pub struct NativeJimInfoProtocol(
    &'static [&'static str],
    tcl_native_model::native_usage::NativeUsageProtocol,
    &'static [crate::SubCommand],
);

/// Whether the original Jim invocation allows current namespace forwarding.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NativeJimInfoScope {
    /// Ordinary info dispatch may invoke the current multiword namespace helper.
    NamespaceAware,
    /// The original exact -nons option selects the direct core table operation.
    DirectCore,
}

pub use tcl_runtime_api::{NativeJimAliasLookupFailure, NativeJimCommandInventoryKind};

/// A selected inventory operation; no actual table or helper is retained here.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NativeJimCommandInventory {
    /// Enumerate the actual flat table with the original optional pattern.
    Flat {
        /// Relative index in the original member operands, excluding the selector.
        pattern: Option<usize>,
        /// The exact -all option includes table names containing `CString` spaces.
        include_spaces: bool,
    },
    /// Invoke the actual current literal `namespace info` command.
    NamespaceHelper,
    /// The core handler rejects these operands before helper invocation.
    WrongArguments,
}

/// Actual original frame/table mode for Jim variable inventories.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NativeJimVariableInventoryKind {
    /// Active frame, including actual links.
    Vars,
    /// Active non-top frame, excluding actual links.
    Locals,
    /// Actual top-frame table, independently of caller namespace.
    Globals,
}
impl NativeJimVariableInventoryKind {
    /// The selected original worker ignores links only for locals.
    #[must_use]
    pub const fn includes_links(self) -> bool {
        !matches!(self, Self::Locals)
    }
    /// The globals worker selects the actual top-frame variable table.
    #[must_use]
    pub const fn uses_global_table(self) -> bool {
        matches!(self, Self::Globals)
    }
}

impl NativeJimInfoScope {
    /// The private namespace-info helper is considered only outside exact -nons.
    /// The caller must reach the genuine namespace getter before this decision.
    #[must_use]
    pub fn variable_inventory_uses_helper(
        self,
        actual_namespace: &[u8],
        pattern: Option<&[u8]>,
    ) -> bool {
        self == Self::NamespaceAware
            && (!actual_namespace.is_empty()
                || pattern.is_some_and(tcl_syntax::naming::is_absolute_bytes))
    }
    /// Exact -nons skips the namespace stage, independently of invocation head.
    #[must_use]
    pub const fn variable_inventory_reads_namespace(self) -> bool {
        matches!(self, Self::NamespaceAware)
    }
    /// Select the original inventory grammar and namespace-helper boundary.
    /// Current namespace bytes must come from the actual retained frame object.
    /// A rooted invocation head is independent of the exact -nons option.
    #[must_use]
    pub fn command_inventory(
        self,
        operand_count: usize,
        first_operand: Option<&[u8]>,
        actual_namespace: &[u8],
    ) -> NativeJimCommandInventory {
        if let Some(selected) = self.command_inventory_preflight(operand_count, first_operand) {
            return selected;
        }
        let rooted_single =
            operand_count == 1 && first_operand.is_some_and(tcl_syntax::naming::is_absolute_bytes);
        if !actual_namespace.is_empty() || rooted_single {
            NativeJimCommandInventory::NamespaceHelper
        } else {
            flat_inventory(operand_count, first_operand)
        }
    }

    /// Decide the core option/arity and exact -nons cases without namespace bytes.
    /// `None` requires the actual namespace getter before the helper decision;
    /// it supplies no namespace, callable or execution authority.
    #[must_use]
    pub fn command_inventory_preflight(
        self,
        operand_count: usize,
        first_operand: Option<&[u8]>,
    ) -> Option<NativeJimCommandInventory> {
        let include_spaces =
            first_operand.is_some_and(|word| tcl_core_types::c_string_extent(word) == b"-all");
        if operand_count > usize::from(include_spaces) + 1 {
            return Some(NativeJimCommandInventory::WrongArguments);
        }
        (self != Self::NamespaceAware).then(|| flat_inventory(operand_count, first_operand))
    }
}

fn flat_inventory(operand_count: usize, first_operand: Option<&[u8]>) -> NativeJimCommandInventory {
    let include_spaces =
        first_operand.is_some_and(|word| tcl_core_types::c_string_extent(word) == b"-all");
    let shift = usize::from(include_spaces);
    NativeJimCommandInventory::Flat {
        pattern: (operand_count == shift + 1).then_some(shift),
        include_spaces,
    }
}

impl NativeJimCommandInventory {
    /// The core inventory handler's own report, after the outer parser accepts
    /// the member. This does not substitute the invocation head for literal info.
    #[must_use]
    pub fn wrong_arguments_message(original_selector: &[u8]) -> Vec<u8> {
        let mut message = b"wrong # args: should be \"info ".to_vec();
        message.extend_from_slice(tcl_core_types::c_string_extent(original_selector));
        message.extend_from_slice(b" ?-all? ?pattern?\"");
        message
    }
}

/// Original-word positions retained by Jim's parser.
#[derive(Clone, Copy, Debug)]
pub enum NativeJimInfoDispatch {
    /// Invoke an actual selected member with the original remaining operands.
    Member {
        /// Static member selected from Jim's declaration.
        name: &'static str,
        /// Original command word, including the internal -nons shift.
        head: usize,
        /// First original member argument.
        arguments: usize,
        /// Independently selected -nons scope; rooting the head does not set it.
        scope: NativeJimInfoScope,
    },
    /// Publish parser usage, listing or diagnostic after any actual helper call.
    Report(NativeJimInfoReport),
}

/// Parser report whose helper/result boundary remains owned by the runtime.
#[derive(Clone, Copy, Debug)]
pub struct NativeJimInfoReport {
    head: usize,
    selector: usize,
    kind: JimInfoReportKind,
}

#[derive(Clone, Copy, Debug)]
enum JimInfoReportKind {
    /// Registered `Jim_InfoCoreCommand` arity, checked before `Jim_ParseSubCmd`.
    CoreWrongArity(tcl_native_model::native_usage::NativeUsageProtocol),
    Missing,
    Commands,
    Usage,
    MemberUsage(&'static str),
    WrongArity(&'static str),
    Unknown,
    Ambiguous,
}

impl NativeJimInfoProtocol {
    /// `Jim_InfoCoreCommand`'s refusal of a resolved command that is not a
    /// procedure, for `info args`, `body` and `statics`.
    #[must_use]
    pub fn not_procedure_message(self, name: &[u8]) -> Vec<u8> {
        let mut message = b"command \"".to_vec();
        message.extend_from_slice(name);
        message.extend_from_slice(b"\" is not a procedure");
        message
    }

    /// Original `Jim_Eval` input for an already selected core member.
    /// These bytes supply no installed helper or execution authority.
    #[must_use]
    pub fn literal_script(self, member: &str) -> Option<&'static [u8]> {
        if !self.names().contains(&member) {
            return None;
        }
        match member {
            "hostname" => Some(b"os.gethostname"),
            "nameofexecutable" => Some(b"{info nameofexecutable}"),
            _ => None,
        }
    }

    /// Select only declared original variable-inventory workers.
    #[must_use]
    pub fn variable_inventory_kind(self, member: &str) -> Option<NativeJimVariableInventoryKind> {
        match member {
            "vars" => Some(NativeJimVariableInventoryKind::Vars),
            "locals" => Some(NativeJimVariableInventoryKind::Locals),
            "globals" => Some(NativeJimVariableInventoryKind::Globals),
            _ => None,
        }
    }
    /// Select the actual command flag for an already accepted canonical member.
    #[must_use]
    pub fn command_inventory_kind(self, member: &str) -> Option<NativeJimCommandInventoryKind> {
        match member {
            "commands" => Some(NativeJimCommandInventoryKind::Commands),
            "procs" => Some(NativeJimCommandInventoryKind::Procs),
            "aliases" => Some(NativeJimCommandInventoryKind::Aliases),
            _ => None,
        }
    }

    /// The original visible declaration passed to the actual current lsort.
    #[must_use]
    pub const fn names(self) -> &'static [&'static str] {
        self.0
    }

    /// Select original word positions in `Jim_InfoCoreCommand`/`Jim_ParseSubCmd`.
    /// Original strcmp equality precedes the counted-length strncmp scan. The callback
    /// supplies checked original bytes; this pure recipe installs no cache.
    pub fn dispatch<E>(
        self,
        word_count: usize,
        mut original: impl FnMut(usize) -> Result<std::rc::Rc<[u8]>, E>,
    ) -> Result<NativeJimInfoDispatch, E> {
        use JimInfoReportKind as K;
        // Jim_CoreCommandsTable registers this worker with minargs=1 and its
        // native usage. JimCallNative checks that arity before entering the
        // generic parser; the selected worker is independent of argv[0].
        if word_count < 2 {
            return Ok(NativeJimInfoDispatch::Report(NativeJimInfoReport {
                head: 0,
                selector: 1,
                kind: K::CoreWrongArity(self.1),
            }));
        }
        let mut head = 0;
        let mut selector = 1;
        if word_count > 2 && tcl_core_types::c_string_extent(&original(selector)?) == b"-nons" {
            head = 1;
            selector = 2;
        }
        let report = |kind, selector| {
            NativeJimInfoDispatch::Report(NativeJimInfoReport {
                head,
                selector,
                kind,
            })
        };
        if selector >= word_count {
            return Ok(report(K::Missing, selector));
        }
        let mut word = original(selector)?;
        let help = tcl_core_types::c_string_extent(&word) == b"-help";
        if help {
            selector += 1;
            if selector >= word_count {
                return Ok(report(K::Usage, selector));
            }
            word = original(selector)?;
        }
        if tcl_core_types::c_string_extent(&word) == b"-commands" {
            return Ok(report(K::Commands, selector));
        }
        let mut partial = None;
        let mut matched = None;
        for (index, name) in self.0.iter().enumerate() {
            if name.as_bytes() == tcl_core_types::c_string_extent(&word) {
                matched = Some(index);
                break;
            }
            // Table entries are ASCII C strings. A NUL in the counted key
            // matches only the same terminating NUL; strncmp then stops.
            let prefix = if word.contains(&0) {
                tcl_core_types::c_string_extent(&word) == name.as_bytes()
            } else {
                name.as_bytes().starts_with(&word)
            };
            if prefix {
                if partial.is_some() {
                    return Ok(report(if help { K::Usage } else { K::Ambiguous }, selector));
                }
                partial = Some(index);
            }
        }
        let Some(index) = matched.or(partial) else {
            return Ok(report(if help { K::Usage } else { K::Unknown }, selector));
        };
        if help {
            return Ok(report(K::MemberUsage(self.2[index].synopsis), selector));
        }
        let arguments = selector + 1;
        if !u16::try_from(word_count - arguments)
            .is_ok_and(|count| self.2[index].arity.accepts(count))
        {
            return Ok(report(K::WrongArity(self.2[index].synopsis), selector));
        }
        Ok(NativeJimInfoDispatch::Member {
            name: self.0[index],
            head,
            arguments,
            scope: if head == 0 {
                NativeJimInfoScope::NamespaceAware
            } else {
                NativeJimInfoScope::DirectCore
            },
        })
    }
}

impl NativeJimInfoReport {
    /// Original head needed by this report, without deriving a table name.
    #[must_use]
    pub const fn head(self) -> usize {
        self.head
    }
    /// Original selector needed only by an unknown/ambiguous diagnostic.
    #[must_use]
    pub const fn selector(self) -> Option<usize> {
        if matches!(
            self.kind,
            JimInfoReportKind::Unknown | JimInfoReportKind::Ambiguous
        ) {
            Some(self.selector)
        } else {
            None
        }
    }
    /// Join separator after actual lsort succeeds. Failed helpers retain their
    /// own result bytes; they do not undergo list conversion or joining.
    #[must_use]
    pub const fn choices_separator(self) -> Option<&'static [u8]> {
        match self.kind {
            JimInfoReportKind::Commands => Some(b" "),
            JimInfoReportKind::Usage
            | JimInfoReportKind::Unknown
            | JimInfoReportKind::Ambiguous => Some(b", "),
            _ => None,
        }
    }
    /// The original parser's completion, independently of the helper completion.
    #[must_use]
    pub const fn succeeds(self) -> bool {
        matches!(
            self.kind,
            JimInfoReportKind::Commands
                | JimInfoReportKind::Usage
                | JimInfoReportKind::MemberUsage(_)
        )
    }
    /// Selected Jim printf/AppendStrings reporting extents. The -commands
    /// result retains the full counted helper result; formatted fields use %s.
    #[must_use]
    pub fn message(self, head: &[u8], selector: &[u8], choices: &[u8]) -> Vec<u8> {
        use JimInfoReportKind as K;
        if let K::CoreWrongArity(usage) = self.kind {
            return usage.render_command_usage_message(head, b"subcommand ?arg ...?");
        }
        let head = tcl_core_types::c_string_extent(head);
        let mut result = Vec::new();
        match self.kind {
            K::CoreWrongArity(_) => unreachable!("registered arity rendered above"),
            K::Commands => return choices.to_vec(),
            K::Missing => {
                result.extend_from_slice(b"wrong # args: should be \"");
                result.extend_from_slice(head);
                result.extend_from_slice(b" command ...\"\nUse \"");
                result.extend_from_slice(head);
                result.extend_from_slice(b" -help ?command?\" for help");
            }
            K::Usage => {
                result.extend_from_slice(b"Usage: \"");
                result.extend_from_slice(head);
                result.extend_from_slice(b" command ... \", where command is one of: ");
                result.extend_from_slice(tcl_core_types::c_string_extent(choices));
            }
            K::MemberUsage(synopsis) | K::WrongArity(synopsis) => {
                result.extend_from_slice(if self.succeeds() {
                    b"Usage: "
                } else {
                    b"wrong # args: should be \""
                });
                result.extend_from_slice(head);
                result.push(b' ');
                result.extend_from_slice(
                    synopsis
                        .strip_prefix("info ")
                        .expect("Jim info synopsis")
                        .as_bytes(),
                );
                if !self.succeeds() {
                    result.push(b'"');
                }
            }
            K::Unknown | K::Ambiguous => {
                result.extend_from_slice(head);
                result.extend_from_slice(if matches!(self.kind, K::Unknown) {
                    b", unknown command \""
                } else {
                    b", ambiguous command \""
                });
                result.extend_from_slice(tcl_core_types::c_string_extent(selector));
                result.extend_from_slice(b"\": should be ");
                result.extend_from_slice(tcl_core_types::c_string_extent(choices));
            }
        }
        result
    }
}
