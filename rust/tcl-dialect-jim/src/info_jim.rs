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

//! Jim's own `info` table, independently of its inherited C command surface.

use tcl_dialect::model::{Family, SpecSurface};
use tcl_registry::native_jim_info::NativeJimInfoMemberTable;
use tcl_registry::prelude::*;

const NO_HOOK: tcl_registry::native_compilation::NativeCompilationSpec =
    tcl_registry::native_compilation::NativeCompilationSpec {
        grammar: tcl_registry::native_compilation::NativeCompilationGrammar::NoHook,
        operation: tcl_registry::SemanticOperationId::Invoke,
        body: tcl_registry::native_compilation::NativeBodyCompilation::Inherit,
    };

// Source proof: naming.info.jim-original-selector-table
// docs/design/analysis/name-resolution-proofs/info-jim-original-selector-table.md
// Jim_InfoCoreCommand owns these rows. No C ensemble worker, compiler hook,
// result-object class or successful-handler receipt is inherited here.
const fn member(
    name: &'static str,
    synopsis: &'static str,
    arity: Arity,
    detail: &'static str,
    roles: &'static [(u8, ArgRole)],
    return_type: Option<TclType>,
    traits: Traits,
) -> SubCommand {
    SubCommand {
        traits,
        name,
        synopsis,
        arity,
        detail,
        arg_roles: roles,
        return_type,
        native_compilation: Some(NO_HOOK),
        ..SubCommand::DEFAULT
    }
}

// Jim's INFO_EXISTS handler uses the selected variable lookup with no-error
// flags. The readonly name query shares its operation, not C compiler entry.
const fn existence(mut subcommand: SubCommand) -> SubCommand {
    let operation =
        tcl_registry::SemanticOperationId::Intrinsic(tcl_registry::IntrinsicId::InfoExists);
    subcommand.semantic_operation = Some(operation);
    subcommand.native_compilation = Some(tcl_registry::native_compilation::NativeCompilationSpec {
        operation,
        ..NO_HOOK
    });
    subcommand
}

const fn completeness(mut subcommand: SubCommand) -> SubCommand {
    subcommand.var_write_typing = tcl_registry::types::VarWriteTyping::Fixed(TclType::String);
    subcommand.traits = subcommand.traits.union(Traits::CONDITIONAL_VARIABLE_WRITE);
    subcommand
}

static SUBCOMMANDS: [SubCommand; 27] = [
    member(
        "alias",
        "info alias command",
        Arity::exact(1),
        "Returns the retained command prefix of an alias.",
        &[(0, ArgRole::CommandName)],
        Some(TclType::List),
        Traits::INTROSPECTS_BY_NAME.union(Traits::REFLECTS_COMMAND_NAMES),
    ),
    member(
        "aliases",
        "info aliases ?-all? ?pattern?",
        Arity::new(0, 2),
        "Lists alias commands, optionally including command names containing spaces and filtering by a pattern.",
        &[],
        Some(TclType::List),
        Traits::REFLECTS_COMMAND_NAMES,
    ),
    member(
        "args",
        "info args procname",
        Arity::exact(1),
        "Returns the procedure's original argument list, including default-value fields.",
        &[(0, ArgRole::CommandName)],
        Some(TclType::List),
        Traits::INTROSPECTS_BY_NAME.union(Traits::REFLECTS_COMMAND_NAMES),
    ),
    member(
        "body",
        "info body procname",
        Arity::exact(1),
        "Returns the procedure's original body object.",
        &[(0, ArgRole::CommandName)],
        Some(TclType::String),
        Traits::INTROSPECTS_BY_NAME.union(Traits::REFLECTS_COMMAND_NAMES),
    ),
    member(
        "channels",
        "info channels ?-all? ?pattern?",
        Arity::new(0, 2),
        "Lists channel commands when the selected Jim build provides aio.",
        &[],
        Some(TclType::List),
        Traits::REFLECTS_COMMAND_NAMES,
    ),
    member(
        "commands",
        "info commands ?-all? ?pattern?",
        Arity::new(0, 2),
        "Lists commands; namespace-aware enumeration can invoke the actual namespace info helper.",
        &[],
        Some(TclType::List),
        Traits::REFLECTS_COMMAND_NAMES,
    ),
    completeness(member(
        "complete",
        "info complete script ?missing?",
        Arity::new(1, 2),
        "Tests script completeness and optionally writes its missing delimiter to a variable.",
        &[(1, ArgRole::VarWrite)],
        Some(TclType::Boolean),
        Traits::empty(),
    )),
    existence(member(
        "exists",
        "info exists varName",
        Arity::exact(1),
        "Tests whether the original variable name resolves to a value.",
        &[(0, ArgRole::VarRead)],
        Some(TclType::Boolean),
        Traits::empty(),
    )),
    member(
        "frame",
        "info frame ?levelNum?",
        Arity::new(0, 1),
        "Reports Jim's procedure-frame depth or the selected frame's source information.",
        &[],
        None,
        Traits::CURRENT_FRAME_INTROSPECTION,
    ),
    member(
        "globals",
        "info globals ?pattern?",
        Arity::new(0, 1),
        "Lists global variables; namespace-aware enumeration can invoke namespace info.",
        &[],
        Some(TclType::List),
        Traits::INTROSPECTS_BY_NAME.union(Traits::CURRENT_FRAME_INTROSPECTION),
    ),
    member(
        "help",
        "info help command",
        Arity::exact(1),
        "Returns native command help or a report that help is unavailable.",
        &[(0, ArgRole::CommandName)],
        Some(TclType::String),
        Traits::INTROSPECTS_BY_NAME.union(Traits::REFLECTS_COMMAND_NAMES),
    ),
    member(
        "hostname",
        "info hostname",
        Arity::exact(0),
        "Evaluates the actual os.gethostname command.",
        &[],
        Some(TclType::String),
        Traits::empty(),
    ),
    member(
        "level",
        "info level ?levelNum?",
        Arity::new(0, 1),
        "Returns the active call depth or the selected call's original arguments.",
        &[],
        None,
        Traits::CURRENT_FRAME_INTROSPECTION,
    ),
    member(
        "locals",
        "info locals ?pattern?",
        Arity::new(0, 1),
        "Lists local variables; namespace-aware enumeration can invoke namespace info.",
        &[],
        Some(TclType::List),
        Traits::INTROSPECTS_BY_NAME.union(Traits::CURRENT_FRAME_INTROSPECTION),
    ),
    member(
        "nameofexecutable",
        "info nameofexecutable",
        Arity::exact(0),
        "Evaluates the actual command whose single name is info nameofexecutable.",
        &[],
        Some(TclType::String),
        Traits::empty(),
    ),
    member(
        "patchlevel",
        "info patchlevel",
        Arity::exact(0),
        "Returns the Jim build description when configured, otherwise its core version.",
        &[],
        Some(TclType::String),
        Traits::empty(),
    ),
    member(
        "procs",
        "info procs ?-all? ?pattern?",
        Arity::new(0, 2),
        "Lists procedure commands; namespace-aware enumeration can invoke namespace info.",
        &[],
        Some(TclType::List),
        Traits::REFLECTS_COMMAND_NAMES,
    ),
    member(
        "references",
        "info references",
        Arity::exact(0),
        "Lists references when the selected Jim build enables references.",
        &[],
        Some(TclType::List),
        Traits::empty(),
    ),
    member(
        "returncodes",
        "info returncodes ?code?",
        Arity::new(0, 1),
        "Returns Jim's completion-code name or its code-to-name dictionary.",
        &[],
        None,
        Traits::empty(),
    ),
    SubCommand {
        source_path_operation: Some(tcl_registry::source_path::SourcePathOperation::ScriptPath),
        ..member(
            "script",
            "info script ?filename?",
            Arity::new(0, 1),
            "Returns or replaces the interpreter's current filename object.",
            &[],
            Some(TclType::String),
            Traits::empty(),
        )
    },
    member(
        "source",
        "info source source ?filename line?",
        Arity::stepped(1, 3, 2),
        "Returns source information, or creates a string with the supplied filename and line.",
        &[],
        None,
        Traits::empty(),
    ),
    member(
        "stacktrace",
        "info stacktrace",
        Arity::exact(0),
        "Returns the current Jim stack-trace object.",
        &[],
        Some(TclType::List),
        Traits::empty(),
    ),
    member(
        "statics",
        "info statics procname",
        Arity::exact(1),
        "Returns the procedure's retained static variable names and values.",
        &[(0, ArgRole::CommandName)],
        Some(TclType::List),
        Traits::INTROSPECTS_BY_NAME.union(Traits::REFLECTS_COMMAND_NAMES),
    ),
    member(
        "tainted",
        "info tainted value",
        Arity::exact(1),
        "Reports the taint bit of the original value object.",
        &[],
        Some(TclType::Boolean),
        Traits::empty(),
    ),
    member(
        "usage",
        "info usage command",
        Arity::exact(1),
        "Returns usage for the selected native command or procedure.",
        &[(0, ArgRole::CommandName)],
        Some(TclType::String),
        Traits::INTROSPECTS_BY_NAME.union(Traits::REFLECTS_COMMAND_NAMES),
    ),
    member(
        "vars",
        "info vars ?pattern?",
        Arity::new(0, 1),
        "Lists visible variables; namespace-aware enumeration can invoke namespace info.",
        &[],
        Some(TclType::List),
        Traits::INTROSPECTS_BY_NAME.union(Traits::CURRENT_FRAME_INTROSPECTION),
    ),
    member(
        "version",
        "info version",
        Arity::exact(0),
        "Returns the Jim interpreter's major and minor core version.",
        &[],
        Some(TclType::String),
        Traits::empty(),
    ),
];

pub(super) static NATIVE_MEMBERS: NativeJimInfoMemberTable<[&'static str; SUBCOMMANDS.len()]> =
    NativeJimInfoMemberTable::new(&SUBCOMMANDS);

/// Jim's own operation table wins over the C ancestry candidate.
pub fn spec() -> CommandSpec {
    CommandSpec {
        name: "info",
        evaluation_contexts: Some(tcl_registry::evaluation_context::EvaluationContextSpec::CALLER),
        surface: Some(tcl_dialect::surface![SpecSurface::core_in(
            Family::Jim,
            &[("0.84", None)]
        )]),
        native_compilation: Some(NO_HOOK),
        arity: Arity::at_least(1),
        subcommands: &SUBCOMMANDS,
        // Jim's listing/miss parser can call current lsort, and individual
        // operations can call namespace info, os.gethostname or a Tcl proc.
        // The table does not close those actual commands' effects.
        side_effects: tcl_registry::knowledge::Knowledge::Partial(&[SideEffect {
            target: SideEffectTarget::InterpState,
            reads: true,
            writes: true,
            ..SideEffect::DEFAULT
        }]),
        hover: Some(HoverSnippet {
            summary: "Information about the selected Jim interpreter",
            synopsis: &["info subcommand ?arg ...?"],
            snippet: "Jim exposes its own 27-operation table, independent of the C Tcl ancestry surface. Unique prefixes are accepted. It includes alias, aliases, channels, help, references, returncodes, source, stacktrace, statics, tainted, usage and version; C TclOO, coroutine, functions, loaded and tclversion operations are absent. Procedure args returns the original parameter list, including default fields. Namespace-aware listings and hostname/name-of-executable reporting can execute the actual selected helper commands.",
            source: "Jim_InfoCoreCommand and Jim_ParseSubCmd (Jim 0.84)",
            examples: "info args myproc\ninfo statics myproc\ninfo version",
            return_value: "Varies by subcommand; the operation table supplies no successful-handler or object-class receipt.",
        }),
        ..CommandSpec::DEFAULT
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tcl_registry::native_jim_info::*;

    #[test]
    fn original_jim_inventory_keeps_core_options_and_namespace_forwarding_separate() {
        // Native proof: naming.info.original-root-and-explicit-nons-command-inventory
        // docs/design/analysis/name-resolution-proofs/info-original-root-and-explicit-nons-command-inventory.md
        // Pure selection is separate from actual table-key ownership and helper execution.
        use NativeJimCommandInventory::{Flat, NamespaceHelper, WrongArguments};
        use NativeJimInfoScope::{DirectCore, NamespaceAware};
        crate::install_test_surface();
        let selected = |scope: NativeJimInfoScope, words: &[&[u8]], namespace: &[u8]| {
            scope.command_inventory(words.len(), words.first().copied(), namespace)
        };
        assert_eq!(
            selected(NamespaceAware, &[b"-all", b"r2286*"], b""),
            Flat {
                pattern: Some(1),
                include_spaces: true
            }
        );
        assert_eq!(
            selected(NamespaceAware, &[b"-all", b"r2286*"], b"N"),
            NamespaceHelper
        );
        assert_eq!(
            selected(DirectCore, &[b"-all", b"r2286*"], b"N"),
            Flat {
                pattern: Some(1),
                include_spaces: true
            }
        );
        assert_eq!(selected(NamespaceAware, &[b"::N::*"], b""), NamespaceHelper);
        assert_eq!(
            selected(NamespaceAware, &[b"-all", b"::N::*"], b""),
            Flat {
                pattern: Some(1),
                include_spaces: true
            }
        );
        assert_eq!(
            selected(DirectCore, &[b"-al", b"r2286*"], b"N"),
            WrongArguments
        );
        assert!(matches!(
            parse(&[b"::info", b"commands", b"r2286*"]),
            NativeJimInfoDispatch::Member {
                scope: NamespaceAware,
                ..
            }
        ));
        assert!(matches!(
            parse(&[b"::info", b"-nons", b"commands", b"r2286*"]),
            NativeJimInfoDispatch::Member {
                scope: DirectCore,
                head: 1,
                arguments: 3,
                ..
            }
        ));
    }

    fn parse(words: &[&[u8]]) -> NativeJimInfoDispatch {
        let dialect = tcl_native_model::InvocationDialect::of_profile(
            tcl_registry::model::resolve_environment("jim").unit_profile(),
        );
        dialect
            .native_jim_info_protocol()
            .unwrap()
            .dispatch(words.len(), |index| {
                Ok::<_, std::convert::Infallible>(std::rc::Rc::from(words[index]))
            })
            .unwrap()
    }

    #[test]
    fn original_jim_core_arity_precedes_generic_info_parser_reporting() {
        crate::install_test_surface();
        // naming.info.original-missing-and-empty-selector-dispatch
        // docs/design/analysis/name-resolution-proofs/info-original-missing-and-empty-selector-dispatch.md
        // Native292 measures bare info independently from empty selector input.
        // Pinned JimCallNative checks the genuine worker's minargs before
        // Jim_ParseSubCmd. The renamed/NUL cases below are renderer controls,
        // not additional public native invocations or command-table claims.
        let NativeJimInfoDispatch::Report(report) = parse(&[b"renamed info"]) else {
            panic!("selected core worker enforces registered minimum arity")
        };
        assert!(!report.succeeds());
        assert_eq!(report.head(), 0);
        assert_eq!(report.selector(), None);
        assert_eq!(report.choices_separator(), None);
        assert_eq!(
            report.message(b"renamed info", b"", b"UNUSED"),
            b"wrong # args: should be \"renamed info subcommand ?arg ...?\""
        );
        assert_eq!(
            report.message(b"renamed\0tail", b"", b"UNUSED"),
            b"wrong # args: should be \"renamed\""
        );
        let NativeJimInfoDispatch::Report(empty_selector) = parse(&[b"info", b""]) else {
            panic!("empty selector enters generic parser")
        };
        assert_eq!(empty_selector.selector(), Some(1));
        assert_eq!(empty_selector.choices_separator(), Some(b", ".as_slice()));
        assert_eq!(
            empty_selector.message(b"info", b"", b"CHOICES"),
            b"info, ambiguous command \"\": should be CHOICES"
        );
    }

    #[test]
    fn original_jim_existence_query_shares_operation_without_c_compiler_admission() {
        crate::install_test_surface();
        // naming.info.jim-original-selector-table
        // docs/design/analysis/name-resolution-proofs/info-jim-original-selector-table.md
        // Source: retained Jim_InfoCoreCommand INFO_EXISTS selects
        // Jim_GetVariable(interp, argv[2], 0), with no required contents read.
        let context = tcl_registry::model::ingress::static_context_for("jimtcl");
        let invocation = context
            .commands()
            .resolve_invocation(
                "info",
                &["exists", "u"],
                context.commands().own_surface_query(),
            )
            .unwrap();
        assert_eq!(
            invocation.semantics.operation,
            tcl_registry::SemanticOperationId::Intrinsic(tcl_registry::IntrinsicId::InfoExists)
        );
        let compiler = invocation.semantics.native_compilation.unwrap();
        assert_eq!(
            compiler.grammar,
            tcl_registry::native_compilation::NativeCompilationGrammar::NoHook
        );
        assert_eq!(compiler.operation, invocation.semantics.operation);
        assert_eq!(invocation.facts().arg_roles, [(0, ArgRole::VarRead)]);
    }

    #[test]
    fn original_jim_parser_keeps_immediate_and_counted_prefix_purposes_separate() {
        crate::install_test_surface();
        // Source proof: naming.info.jim-original-selector-table
        // docs/design/analysis/name-resolution-proofs/info-jim-original-selector-table.md
        assert!(matches!(
            parse(&[b"info", b"body\0\xff", b"p"]),
            NativeJimInfoDispatch::Member {
                name: "body",
                arguments: 2,
                ..
            }
        ));
        let NativeJimInfoDispatch::Report(encoded) = parse(&[b"info", b"body\xc0\x80"]) else {
            panic!("encoded zero is not CString termination")
        };
        assert!(!encoded.succeeds());
        assert_eq!(
            encoded.message(b"info", b"body\xc0\x80", b"CHOICES"),
            b"info, unknown command \"body\xc0\x80\": should be CHOICES"
        );
        let NativeJimInfoDispatch::Report(list) = parse(&[b"info", b"-commands\0tail", b"ignored"])
        else {
            panic!("immediate -commands comparison")
        };
        assert!(list.succeeds());
        assert_eq!(list.message(b"info", b"", b"A\0B"), b"A\0B");
        let NativeJimInfoDispatch::Report(help) = parse(&[b"info", b"-help", b"co"]) else {
            panic!("ambiguous help reports general usage")
        };
        assert!(help.succeeds());
        assert_eq!(help.choices_separator(), Some(b", ".as_slice()));
        let NativeJimInfoDispatch::Report(shifted) = parse(&[b"info", b"-nons", b"absent"]) else {
            panic!("internal namespace shift")
        };
        assert_eq!(shifted.head(), 1);
        assert_eq!(
            shifted.message(b"-nons", b"absent", b"CHOICES"),
            b"-nons, unknown command \"absent\": should be CHOICES"
        );
    }

    fn decode_original_info_hex(encoded: &str) -> Vec<u8> {
        encoded
            .as_bytes()
            .as_chunks::<2>()
            .0
            .iter()
            .map(|pair| u8::from_str_radix(std::str::from_utf8(pair).unwrap(), 16).unwrap())
            .collect()
    }

    fn assert_original_jim_info_arity(subcommand: &SubCommand) {
        let path = format!(
            "{}/../tcl-registry/tests/data/native_info_inventory_original/jim/exact-{}/stdout.tsv",
            env!("CARGO_MANIFEST_DIR"),
            subcommand.name
        );
        let captured = std::fs::read_to_string(path).unwrap();
        let row = captured
            .lines()
            .find(|line| line.starts_with("INFO|1|"))
            .unwrap();
        let encoded = row.split('|').nth(3).unwrap();
        let bytes = decode_original_info_hex(encoded);
        assert_eq!(
            bytes,
            format!("wrong # args: should be \"{}\"", subcommand.synopsis).as_bytes()
        );
        let selector = subcommand.name.as_bytes();
        let mut words = [b"x".as_slice(); 12];
        words[0] = b"info";
        words[1] = selector;
        let NativeJimInfoDispatch::Report(report) = parse(&words) else {
            panic!("expected Jim arity diagnostic for {}", subcommand.name);
        };
        assert!(!report.succeeds());
        assert_eq!(report.message(b"info", selector, b""), bytes);
    }

    #[test]
    fn original_jim_info_inventory_and_arities_match_native_rows() {
        crate::install_test_surface();
        // Native proof: naming.info.jim-original-selector-table
        // docs/design/analysis/name-resolution-proofs/info-jim-original-selector-table.md
        let context = tcl_registry::model::static_context_for("jim");
        let selected = context.resolve_command("info").unwrap();
        assert_eq!(selected.subcommands.len(), 27);
        let captured = include_str!(
            "../../tcl-registry/tests/data/native_info_inventory_original/jim/inventory-jim-list/stdout.tsv"
        );
        let row = captured
            .lines()
            .find(|line| line.starts_with("INFO|0|"))
            .unwrap();
        let encoded = row.split('|').nth(3).unwrap();
        let bytes = decode_original_info_hex(encoded);
        let names: Vec<_> = selected
            .subcommands
            .iter()
            .map(|member| member.name)
            .collect();
        assert_eq!(names.join(" ").as_bytes(), bytes);
        let actual = tcl_native_model::InvocationDialect::of_profile(
            tcl_registry::model::resolve_environment("jim").unit_profile(),
        );
        assert_eq!(actual.native_jim_info_member_names().unwrap(), names);
        assert_eq!(actual.native_jim_info_protocol().unwrap().names(), names);
        let mut missing = actual;
        missing.core_point = None;
        assert_eq!(missing.native_jim_info_member_names(), None);
        let mut foreign = actual;
        foreign.native_family = Some(Family::Tcl);
        assert_eq!(foreign.native_jim_info_member_names(), None);
        for subcommand in selected.subcommands {
            assert_original_jim_info_arity(subcommand);
            // Software descriptor facts are separate from the public arity row.
            let expected_operation = if subcommand.name == "exists" {
                Some(tcl_registry::SemanticOperationId::Intrinsic(
                    tcl_registry::IntrinsicId::InfoExists,
                ))
            } else {
                None
            };
            assert_eq!(subcommand.semantic_operation, expected_operation);
            let expected = tcl_registry::native_compilation::NativeCompilationSpec {
                operation: expected_operation.unwrap_or(tcl_registry::SemanticOperationId::Invoke),
                ..NO_HOOK
            };
            assert_eq!(subcommand.native_compilation, Some(expected));
            assert!(subcommand.inline_codegen_hook.is_none());
            assert!(subcommand.successful_handler.is_none());
        }
        for absent in [
            "class",
            "object",
            "coroutine",
            "functions",
            "loaded",
            "default",
            "tclversion",
            "cmdcount",
        ] {
            assert!(!names.contains(&absent));
        }
        for version in ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1"] {
            let c_context = tcl_registry::model::static_context_for(version);
            let c_info = c_context.resolve_command("info").unwrap();
            let actual = tcl_native_model::InvocationDialect::of_profile(
                tcl_registry::model::resolve_environment(version).unit_profile(),
            );
            assert_eq!(actual.native_jim_info_member_names(), None);
            assert!(actual.native_jim_info_protocol().is_none());
            assert!(c_info.subcommands.iter().any(|sub| sub.name == "functions"));
            assert!(!c_info.subcommands.iter().any(|sub| sub.name == "statics"));
        }
        let complete = selected
            .subcommands
            .iter()
            .find(|subcommand| subcommand.name == "complete")
            .unwrap();
        assert_eq!(complete.arg_roles, &[(1, ArgRole::VarWrite)]);
        let source = selected
            .subcommands
            .iter()
            .find(|subcommand| subcommand.name == "source")
            .unwrap();
        assert!(source.arity.accepts(1));
        assert!(!source.arity.accepts(2));
        assert!(source.arity.accepts(3));
    }
    #[test]
    fn inventory_preflight_keeps_namespace_unavailable_until_the_reached_stage() {
        use tcl_registry::native_jim_info::{
            NativeJimCommandInventory as Inventory, NativeJimInfoScope as Scope,
        };
        crate::install_test_surface();
        assert_eq!(
            Scope::DirectCore.command_inventory_preflight(0, None),
            Some(Inventory::Flat {
                pattern: None,
                include_spaces: false
            })
        );
        assert_eq!(
            Scope::NamespaceAware.command_inventory_preflight(0, None),
            None
        );
        assert_eq!(
            Scope::NamespaceAware.command_inventory_preflight(1, Some(b"::target")),
            None
        );
        assert_eq!(
            Scope::NamespaceAware.command_inventory_preflight(2, Some(b"target")),
            Some(Inventory::WrongArguments)
        );
        assert_eq!(
            Scope::DirectCore.command_inventory_preflight(2, Some(b"target")),
            Some(Inventory::WrongArguments)
        );
        assert_eq!(
            Scope::NamespaceAware.command_inventory_preflight(2, Some(b"-all")),
            None
        );
        assert_eq!(
            Scope::DirectCore.command_inventory_preflight(2, Some(b"-all")),
            Some(Inventory::Flat {
                pattern: Some(1),
                include_spaces: true
            })
        );
    }
}

#[cfg(test)]
mod variable_inventory_tests {
    use tcl_registry::native_jim_info::{
        NativeJimInfoScope as Scope, NativeJimVariableInventoryKind as Kind,
    };
    #[test]
    fn variable_inventory_scope_keeps_exact_nons_and_actual_namespace_helper_stage() {
        crate::install_test_surface();
        assert!(!Scope::DirectCore.variable_inventory_reads_namespace());
        assert!(Scope::NamespaceAware.variable_inventory_reads_namespace());
        assert!(!Scope::DirectCore.variable_inventory_uses_helper(b"42", Some(b"::name")));
        assert!(Scope::NamespaceAware.variable_inventory_uses_helper(b"42", None));
        assert!(Scope::NamespaceAware.variable_inventory_uses_helper(b"", Some(b"::name")));
        assert!(!Scope::NamespaceAware.variable_inventory_uses_helper(b"", Some(b"name")));
        assert!(!Scope::NamespaceAware.variable_inventory_uses_helper(b"", None));
        assert!(Kind::Globals.uses_global_table());
        assert!(!Kind::Vars.uses_global_table());
        assert!(!Kind::Locals.includes_links());
        assert!(Kind::Vars.includes_links());
    }
}
