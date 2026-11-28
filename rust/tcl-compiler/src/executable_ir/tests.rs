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

use super::*;

use tcl_lexer::Span;

fn source(span: u32) -> SourceSite {
    SourceSite::source(Span::new(span, span + 1))
}

fn literal(text: &str, span: u32) -> WordExpr {
    WordExpr::Literal {
        text: text.to_owned(),
        source: source(span),
    }
}

#[test]
fn completed_cell_names_keep_literal_sigils_empty_roots_and_elements() {
    for (value, root, element) in [
        ("", "", false),
        ("$name", "$name", false),
        ("[name]", "[name]", false),
        ("a($key)", "a", true),
        ("($key)", "", true),
        ("()", "", true),
        ("a(b)c", "a(b)c", false),
    ] {
        assert_eq!(
            CellReference::from_name_data(value),
            CellReference::Named {
                name: root.to_owned(),
                element,
            }
        );
    }
}

#[test]
fn completion_switch_accepts_a_custom_completion_code() {
    let function_id = ExecutableFunctionId::new(3);
    let block0 = ExecutableBlockId::new(function_id, 0);
    let block1 = ExecutableBlockId::new(function_id, 1);
    let block2 = ExecutableBlockId::new(function_id, 2);
    let block3 = ExecutableBlockId::new(function_id, 3);
    let block4 = ExecutableBlockId::new(function_id, 4);
    let block5 = ExecutableBlockId::new(function_id, 5);
    let word_completion = CompletionId::new(function_id, 0);
    let argv_completion = CompletionId::new(function_id, 1);
    let completion = CompletionId::new(function_id, 2);
    let argv = ExecutableArgvId::new(function_id, 0);
    let value = ExecutableValueId::new(function_id, 0);
    let site = source(0);
    let invocation = GenericInvoke {
        completion,
        argv,
        resolution: InvocationResolution::Unresolved(
            OwnedInvocationResolutionUnresolved::UnknownLiteralHead {
                spelling: "fixture".to_owned(),
            },
        ),
        original_words: vec![literal("fixture", 0)],
        source_binding: None,
        effective_words: None,
        node: NodeId::from_path(vec![0]),
        source: site.clone(),
    };
    let function = ExecutableFunction::new(
        function_id,
        block0,
        vec![
            ExecutableBlock {
                id: block0,
                instructions: vec![ExecutableInstruction::EvaluateWord {
                    value,
                    completion: word_completion,
                    word: literal("fixture", 0),
                    node: NodeId::from_path(vec![0]),
                    source: site,
                }],
                terminator: Some(ExecutableTerminator::CompletionSwitch {
                    completion: word_completion,
                    cases: vec![CompletionCase {
                        code: CompletionCode::Ok,
                        target: block1,
                    }],
                    default: block4,
                }),
            },
            ExecutableBlock {
                id: block1,
                instructions: vec![ExecutableInstruction::BuildArgv {
                    argv,
                    completion: argv_completion,
                    entries: vec![ArgvEntry::Value(value)],
                }],
                terminator: Some(ExecutableTerminator::CompletionSwitch {
                    completion: argv_completion,
                    cases: vec![CompletionCase {
                        code: CompletionCode::Ok,
                        target: block2,
                    }],
                    default: block5,
                }),
            },
            ExecutableBlock {
                id: block2,
                instructions: vec![ExecutableInstruction::Invoke(invocation)],
                terminator: Some(ExecutableTerminator::CompletionSwitch {
                    completion,
                    cases: vec![CompletionCase {
                        code: CompletionCode::Other(91),
                        target: block3,
                    }],
                    default: block3,
                }),
            },
            ExecutableBlock {
                id: block3,
                instructions: Vec::new(),
                terminator: Some(ExecutableTerminator::ReturnCompletion(completion)),
            },
            ExecutableBlock {
                id: block4,
                instructions: Vec::new(),
                terminator: Some(ExecutableTerminator::ReturnCompletion(word_completion)),
            },
            ExecutableBlock {
                id: block5,
                instructions: Vec::new(),
                terminator: Some(ExecutableTerminator::ReturnCompletion(argv_completion)),
            },
        ],
    );
    function
        .validate()
        .expect("custom Tcl codes are valid switch arms");
}

#[test]
fn value_availability_uses_cfg_dominance_not_block_vector_order() {
    let function_id = ExecutableFunctionId::new(6);
    let block0 = ExecutableBlockId::new(function_id, 0);
    let block1 = ExecutableBlockId::new(function_id, 1);
    let block2 = ExecutableBlockId::new(function_id, 2);
    let block3 = ExecutableBlockId::new(function_id, 3);
    let value = ExecutableValueId::new(function_id, 0);
    let word_completion = CompletionId::new(function_id, 0);
    let argv = ExecutableArgvId::new(function_id, 0);
    let argv_completion = CompletionId::new(function_id, 1);
    let node = NodeId::from_path(vec![0]);
    let function = ExecutableFunction::new(
        function_id,
        block0,
        vec![
            ExecutableBlock {
                id: block0,
                instructions: Vec::new(),
                terminator: Some(ExecutableTerminator::Goto(block2)),
            },
            ExecutableBlock {
                id: block1,
                instructions: vec![ExecutableInstruction::BuildArgv {
                    argv,
                    completion: argv_completion,
                    entries: vec![ArgvEntry::Value(value)],
                }],
                terminator: Some(ExecutableTerminator::ReturnCompletion(argv_completion)),
            },
            ExecutableBlock {
                id: block2,
                instructions: vec![ExecutableInstruction::EvaluateWord {
                    value,
                    completion: word_completion,
                    word: literal("fixture", 0),
                    node,
                    source: source(0),
                }],
                terminator: Some(ExecutableTerminator::CompletionSwitch {
                    completion: word_completion,
                    cases: vec![CompletionCase {
                        code: CompletionCode::Ok,
                        target: block1,
                    }],
                    default: block3,
                }),
            },
            ExecutableBlock {
                id: block3,
                instructions: Vec::new(),
                terminator: Some(ExecutableTerminator::ReturnCompletion(word_completion)),
            },
        ],
    );
    function
        .validate()
        .expect("the definition dominates its use despite vector order");
}
