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

//! Original compiled foreach/lmap auxiliary groups and iterator ownership.

use super::{
    drop_fresh, obj, unavailable, BodyExecution, BodyListArguments, BodyListFrame, Builder, Cell,
    Code, CommandInstruction, EvaluatedTarget, Interp, NativeBodyArtifact, NativeCompilerWords,
    NativeStringProtocol, Operation, PreparedControlOperands, TclObj, ValueError,
};
use tcl_native_model::native_control_compilation::{
    NativeControlCompilation, NativeControlOutcome,
};
use tcl_native_model::native_each_compilation::{
    native_compiled_each_storage, NativeCompiledEachStorage as Storage, NativeEachCollection,
    NativeEachInstruction,
};

pub(super) struct EachOperation {
    recipe: NativeEachInstruction,
    pub(super) prepared: PreparedControlOperands,
    slots: Vec<Vec<usize>>,
    empty: Option<usize>,
}

impl Builder<'_> {
    pub(super) fn each_operation(
        &mut self,
        captured: &NativeCompilerWords<'_>,
        selected: NativeControlCompilation<NativeEachInstruction>,
        depth: u32,
    ) -> Result<Operation, tcl_cmd_core::CmdError> {
        let prepared = self.prepare_control_steps(captured, &selected.preparations, depth)?;
        let recipe = match selected.outcome {
            NativeControlOutcome::Generic => return Ok(Operation::Invoke),
            NativeControlOutcome::Rejected(failure) => {
                return Err((self.reject_native_compilation(failure)).into());
            }
            NativeControlOutcome::Inline(recipe) => recipe,
        };
        let protocol = self
            .interp
            .native_invocation_dialect()
            .native_compiled_variable_protocol()
            .ok_or_else(|| unavailable("native iterator local issuer"))?;
        let slots = recipe
            .groups
            .iter()
            .map(|group| {
                group
                    .variables
                    .iter()
                    .map(|name| {
                        self.lvt
                            .find_native(protocol, name)
                            .ok_or_else(|| unavailable("native iterator auxiliary local"))
                    })
                    .collect::<Result<Vec<_>, ValueError>>()
            })
            .collect::<Result<Vec<_>, ValueError>>()?;
        let empty = (recipe.collection == NativeEachCollection::Foreach)
            .then(|| self.literals.intern_bytes(b""));
        Ok(Operation::Each(EachOperation {
            recipe,
            prepared,
            slots,
            empty,
        }))
    }
}

// TclListObjCopy(NULL) returns an rc-0 working header in C8.5 STEP4.
// Its backing owns the original members until the group finishes.
struct GroupListCopy {
    original: *mut TclObj,
    _lifetime: obj::NativeObjectLifetime,
}
impl GroupListCopy {
    fn new(
        interpreter: &Interp,
        original: *mut TclObj,
        protocol: NativeStringProtocol,
        captured: &BodyListArguments,
    ) -> Result<Self, tcl_cmd_core::CmdError> {
        let copy = crate::list::native_list_copy_using(
            original,
            protocol,
            &|| captured.check(interpreter),
            &|error| captured.refuse(error),
        )?
        .into_native_unowned();
        Ok(Self {
            original: copy,
            _lifetime: obj::NativeObjectLifetime::retain(copy),
        })
    }
}
impl Drop for GroupListCopy {
    fn drop(&mut self) {
        if !obj::allocation_is_live(self.original) {
            return;
        }
        // SAFETY: the allocation-only lease keeps this exact reached header valid.
        if unsafe { (*self.original).ref_count == 0 } {
            drop_fresh(self.original);
        } else {
            // SAFETY: a callback-retained working header has a native reference.
            unsafe { obj::decr_ref_count(self.original) };
        }
    }
}

struct StackGroup {
    original: obj::Owned,
    length: usize,
}

#[derive(Default)]
struct StackGroups(Vec<StackGroup>);
impl core::ops::Deref for StackGroups {
    type Target = Vec<StackGroup>;
    fn deref(&self) -> &Self::Target {
        &self.0
    }
}
impl core::ops::DerefMut for StackGroups {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}
impl Drop for StackGroups {
    fn drop(&mut self) {
        while let Some(group) = self.0.pop() {
            drop(group);
        }
    }
}

// C's two private stack headers carry counters and a borrowed auxiliary
// pointer. Keep those payloads separate from our plain-string capacity slot.
struct StackIteration<'a> {
    _auxiliary: obj::Owned,
    _recipe: &'a NativeEachInstruction,
    _counts: obj::Owned,
    position: Cell<usize>,
    maximum: usize,
}
impl<'a> StackIteration<'a> {
    fn new(recipe: &'a NativeEachInstruction, maximum: usize) -> Self {
        let counts = obj::Owned::fresh(obj::new_string_bytes(b""));
        let auxiliary = obj::Owned::fresh(obj::new_string_bytes(b""));
        Self {
            _auxiliary: auxiliary,
            _recipe: recipe,
            _counts: counts,
            position: Cell::new(0),
            maximum,
        }
    }
    fn next(&self) -> Option<usize> {
        let iteration = self.position.get();
        if iteration >= self.maximum {
            return None;
        }
        self.position.set(iteration + 1);
        Some(iteration)
    }
}

impl Interp {
    fn each_temporary(&mut self, slot: usize) -> Result<*mut TclObj, Code> {
        let value = self
            .frames
            .borrow()
            .native_compiled_temporary(slot)
            .ok()
            .flatten();
        value.ok_or_else(|| {
            self.report_cmd_error(unavailable("native iterator actual temporary value").into())
        })
    }

    fn each_store_temporary(&mut self, slot: usize, value: *mut TclObj) -> Result<(), Code> {
        let stored = self.store_native_compiled_temporary_checked(slot, value);
        stored.map_err(|_| {
            self.report_cmd_error(unavailable("native iterator actual temporary cell").into())
        })
    }

    fn each_counter(&mut self, slot: usize, iteration: i64) -> Result<(), Code> {
        let previous = self
            .frames
            .borrow()
            .native_compiled_temporary(slot)
            .ok()
            .flatten();
        if let Some(original) = previous {
            let captured = BodyListArguments::capture(self, original, Some(slot))
                .map_err(|error| self.report_cmd_error(error))?;
            let actual = self.clone();
            obj::change_type_with_stage_check::<tcl_cmd_core::CmdError>(
                original,
                &obj::TCL_INT_TYPE,
                iteration as u64,
                &mut || captured.check(&actual),
            )
            .map_err(|error| self.report_cmd_error(error))?;
            obj::invalidate_string(original);
            captured
                .check(self)
                .map_err(|error| self.report_cmd_error(error))
        } else {
            let value = obj::Owned::fresh(obj::new_wide_int_obj(iteration));
            self.each_store_temporary(slot, value.as_ptr())
        }
    }

    fn each_list_length(&mut self, captured: &BodyListArguments) -> Result<usize, Code> {
        captured
            .length(self)
            .map_err(|error| self.report_cmd_error(error))
    }

    fn each_assign(
        &mut self,
        name: &[u8],
        slot: usize,
        original: *mut TclObj,
        entered: &crate::interp::native_arguments::OriginalArguments,
        frame: &BodyListFrame,
    ) -> Result<(), Code> {
        let actual = self.clone();
        let stage = || frame.check(&actual, entered);
        stage().map_err(|error| self.report_cmd_error_using(error, Some(&stage)))?;
        let reached = (|| {
            let target = EvaluatedTarget {
                root: name.to_vec(),
                element: None,
                original_name: None,
                original_index: None,
                combined: false,
            };
            let captured =
                self.body_capture_target_with_check(&target, Some(slot), true, Some(&stage))?;
            let traced = self.original_variable_trace_requires_name(&captured.home, None, b"write");
            let temporary = (traced
                && self.native_invocation_dialect().tcl_version
                    == Some(tcl_dialect::TclVersion::V8_4))
            .then(|| obj::Owned::retain(original));
            let stored = captured.receiver.store(original);
            stage().map_err(|error| self.report_cmd_error_using(error, Some(&stage)))?;
            stored.map_err(|error| {
                crate::builtins::var_error_using(self, name, error, Some(&stage))
            })?;
            if traced {
                let access = self.trace_access(name, name, None, &captured.home, false);
                let traced = self
                    .fire_var_trace_resolved(&captured.home, &access, b"write")
                    .map_err(|first| self.refuse_native_execution(first))?;
                stage().map_err(|error| self.report_cmd_error_using(error, Some(&stage)))?;
                if traced.is_guest_error() {
                    return Err(crate::builtins::var_error_using(
                        self,
                        name,
                        crate::frame::VarError::TraceError,
                        Some(&stage),
                    ));
                }
            }
            stage().map_err(|error| self.report_cmd_error_using(error, Some(&stage)))?;
            drop(temporary);
            stage().map_err(|error| self.report_cmd_error_using(error, Some(&stage)))?;
            if self.host_refusal_pending() {
                return Err(Code::Error);
            }
            Ok(())
        })();
        stage().map_err(|error| self.report_cmd_error_using(error, Some(&stage)))?;
        reached
    }

    pub(super) fn execute_body_each(
        &mut self,
        artifact: &NativeBodyArtifact,
        command: &CommandInstruction,
        operation: &EachOperation,
        execution: &mut BodyExecution,
    ) -> Result<Code, Code> {
        let original = crate::interp::native_arguments::OriginalArguments::enter(self, &[])
            .map_err(|error| self.report_cmd_error(error))?;
        let frame = BodyListFrame::capture(self);
        let reached = self.execute_body_each_with_original(
            artifact, command, operation, execution, &original, &frame,
        );
        frame
            .check(self, &original)
            .map_err(|error| self.report_cmd_error(error))?;
        reached
    }

    fn execute_body_each_with_original(
        &mut self,
        artifact: &NativeBodyArtifact,
        command: &CommandInstruction,
        operation: &EachOperation,
        execution: &mut BodyExecution,
        entered: &crate::interp::native_arguments::OriginalArguments,
        frame: &BodyListFrame,
    ) -> Result<Code, Code> {
        let storage = native_compiled_each_storage(operation.recipe.version);
        let protocol = artifact.stamp.source_protocol;
        let collected = (operation.recipe.collection == NativeEachCollection::Lmap)
            .then(|| obj::Owned::fresh(crate::list::new_list_obj_native(&[], protocol)));
        let mut stack_groups = StackGroups::default();
        // Every value expression is outside the body exception range.
        for (index, group) in operation.recipe.groups.iter().enumerate() {
            let original = self.body_control_operand(
                artifact,
                command,
                &operation.prepared,
                &group.values,
                execution,
            )?;
            frame
                .check(self, entered)
                .map_err(|error| self.report_cmd_error(error))?;
            if execution.done {
                return Ok(Code::Return);
            }
            if storage == Storage::StackLists {
                stack_groups.push(StackGroup {
                    original,
                    length: 0,
                });
            } else {
                self.each_store_temporary(
                    operation.prepared.temporaries[index],
                    original.as_ptr(),
                )?;
            }
        }
        let mut maximum = 0;
        if storage == Storage::StackLists {
            for (group, source) in operation.recipe.groups.iter().zip(stack_groups.iter_mut()) {
                let captured = BodyListArguments::capture(self, source.original.as_ptr(), None)
                    .map_err(|error| self.report_cmd_error(error))?;
                source.length = self.each_list_length(&captured)?;
                if obj::is_shared(source.original.as_ptr()) {
                    let actual = self.clone();
                    source.original = crate::list::native_list_copy_using(
                        source.original.as_ptr(),
                        protocol,
                        &|| captured.check(&actual),
                        &|error| captured.refuse(error),
                    )
                    .map_err(|error| self.report_cmd_error(error))?;
                    captured
                        .check_selection(self)
                        .map_err(|error| self.report_cmd_error(error))?;
                }
                maximum = maximum.max(source.length.div_ceil(group.variables.len()));
            }
        }
        let counter = if storage == Storage::StackLists {
            None
        } else {
            let slot = *operation.prepared.temporaries.last().ok_or_else(|| {
                self.report_cmd_error(unavailable("native iterator counter local").into())
            })?;
            self.each_counter(slot, -1)?;
            Some(slot)
        };
        let stack_iteration = (storage == Storage::StackLists)
            .then(|| StackIteration::new(&operation.recipe, maximum));
        let mut iteration = 0usize;
        loop {
            frame
                .check(self, entered)
                .map_err(|error| self.report_cmd_error(error))?;
            if let Some(counter) = counter {
                let value = i64::try_from(iteration).map_err(|_| {
                    self.report_cmd_error(unavailable("native iterator counter extent").into())
                })?;
                self.each_counter(counter, value)?;
                frame
                    .check(self, entered)
                    .map_err(|error| self.report_cmd_error(error))?;
                let mut continues = false;
                for (index, group) in operation.recipe.groups.iter().enumerate() {
                    let original = self.each_temporary(operation.prepared.temporaries[index])?;
                    let captured = BodyListArguments::capture(
                        self,
                        original,
                        Some(operation.prepared.temporaries[index]),
                    )
                    .map_err(|error| self.report_cmd_error(error))?;
                    let length = self.each_list_length(&captured)?;
                    continues |= iteration < length.div_ceil(group.variables.len());
                }
                if !continues {
                    break;
                }
            } else if let Some(cursor) = &stack_iteration {
                let Some(next) = cursor.next() else {
                    break;
                };
                iteration = next;
            }
            for (index, group) in operation.recipe.groups.iter().enumerate() {
                frame
                    .check(self, entered)
                    .map_err(|error| self.report_cmd_error(error))?;
                let original = if storage == Storage::StackLists {
                    stack_groups[index].original.as_ptr()
                } else {
                    self.each_temporary(operation.prepared.temporaries[index])?
                };
                let captured = BodyListArguments::capture(
                    self,
                    original,
                    (storage != Storage::StackLists).then(|| operation.prepared.temporaries[index]),
                )
                .map_err(|error| self.report_cmd_error(error))?;
                let copy = if storage == Storage::LocalGroupCopy {
                    Some(
                        GroupListCopy::new(self, original, protocol, &captured)
                            .map_err(|error| self.report_cmd_error(error))?,
                    )
                } else {
                    None
                };
                let selected = copy.as_ref().map_or(original, |copy| copy.original);
                let selected_header = BodyListArguments::capture(self, selected, None)
                    .map_err(|error| self.report_cmd_error(error))?;
                let actual = self.clone();
                let check = || {
                    captured.check(&actual)?;
                    selected_header.check(&actual)
                };
                let members = if storage == Storage::LocalRefetch {
                    None
                } else {
                    Some(
                        crate::list::list_elements_native_using(
                            selected,
                            protocol,
                            &check,
                            &|error| captured.refuse(error),
                        )
                        .map_err(|error| self.report_cmd_error(error))?,
                    )
                };
                let first_value_index =
                    iteration
                        .checked_mul(group.variables.len())
                        .ok_or_else(|| {
                            self.report_cmd_error(
                                unavailable("native iterator value extent").into(),
                            )
                        })?;
                for (value_index, (variable, name)) in
                    (first_value_index..).zip(group.variables.iter().enumerate())
                {
                    let refreshed;
                    let elements = if let Some(elements) = &members {
                        elements
                    } else {
                        refreshed = crate::list::list_elements_native_using(
                            selected,
                            protocol,
                            &check,
                            &|error| captured.refuse(error),
                        )
                        .map_err(|error| {
                            if error.native_execution_refusal().is_some() {
                                self.report_cmd_error(error)
                            } else {
                                self.report_cmd_error(
                                    unavailable("native C8.4 compiled iterator fatal refetch")
                                        .into(),
                                )
                            }
                        })?;
                        &refreshed
                    };
                    let fresh = elements
                        .get(value_index)
                        .is_none()
                        .then(|| obj::new_string_bytes(b""));
                    let value = elements
                        .get(value_index)
                        .copied()
                        .or(fresh)
                        .expect("native iterator value");
                    let lifetime = fresh.map(obj::NativeObjectLifetime::retain);
                    let result = self.each_assign(
                        name,
                        operation.slots[index][variable],
                        value,
                        entered,
                        frame,
                    );
                    if fresh.is_some() && obj::allocation_is_live(value) {
                        // SAFETY: the lifetime lease keeps the actual fresh header readable.
                        if unsafe { (*value).ref_count == 0 } {
                            drop_fresh(value);
                        }
                    }
                    drop(lifetime);
                    check().map_err(|error| self.report_cmd_error(error))?;
                    result?;
                }
            }
            frame
                .check(self, entered)
                .map_err(|error| self.report_cmd_error(error))?;
            let code = self.execute_body_region(artifact, operation.recipe.body_span, execution);
            frame
                .check(self, entered)
                .map_err(|error| self.report_cmd_error(error))?;
            if execution.done || self.host_refusal_pending() || self.exit_pending() {
                return Ok(code);
            }
            match code {
                Code::Ok => {
                    if let Some(accumulator) = &collected {
                        let captured = BodyListArguments::capture(self, accumulator.as_ptr(), None)
                            .map_err(|error| self.report_cmd_error(error))?;
                        let result = crate::interp::native_arguments::OriginalArguments::enter(
                            self,
                            &[self.result_obj()],
                        )
                        .map_err(|error| self.report_cmd_error(error))?;
                        let actual = self.clone();
                        crate::list::append_prepared_native_elements_using(
                            accumulator.as_ptr(),
                            &[self.result_obj()],
                            protocol,
                            &|| {
                                captured.check(&actual)?;
                                result.check_for(&actual)
                            },
                            &|error| captured.refuse(error),
                        )
                        .map_err(|error| self.report_cmd_error(error))?;
                    }
                }
                Code::Continue if !execution.leaves_loops => {}
                Code::Break => break,
                other => return Ok(other),
            }
            iteration = iteration.checked_add(1).ok_or_else(|| {
                self.report_cmd_error(unavailable("native iterator iteration extent").into())
            })?;
        }
        drop(stack_iteration);
        drop(stack_groups);
        frame
            .check(self, entered)
            .map_err(|error| self.report_cmd_error(error))?;
        if let Some(collected) = collected {
            self.set_result(collected.as_ptr());
        } else {
            self.set_result(
                artifact
                    .literals
                    .original(operation.empty.expect("native foreach empty result"))
                    .expect("native foreach registered result"),
            );
        }
        Ok(Code::Ok)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::interp::native_body_artifact::cache;
    mod original_sources {
        include!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../rust/tcl-registry/tests/data/native_each_try_compilation/cases.rs"
        ));
    }

    fn decode(hex: &str) -> Vec<u8> {
        hex.as_bytes()
            .chunks_exact(2)
            .map(|pair| u8::from_str_radix(core::str::from_utf8(pair).unwrap(), 16).unwrap())
            .collect()
    }

    #[test]
    fn native_stack_iterator_keeps_object_storage_through_three_advances_and_retirement() {
        crate::counters::reset();
        {
            let mut interp = Interp::with_native_core(
                crate::interp::default_host(),
                crate::environment::profile_for_dialect("tcl8.6"),
                tcl_registry::special_vars::NativeBootstrapInputs::default(),
            )
            .unwrap();
            let body = obj::Owned::fresh(obj::new_string_bytes(
                b"foreach cmd {add format scan} {proc ::tcl::clock::$cmd args {return deferred}}; set marker after",
            ));
            interp.define_proc(b"boot", Vec::new(), body.as_ptr());
            assert_eq!(interp.eval_str(b"boot"), Code::Ok);
            assert!(!interp.host_refusal_pending());
            assert_eq!(interp.result_bytes(), b"after");
            let artifact = cache(body.as_ptr()).expect("actual compiled iterator artifact");
            let recipe = artifact
                .scripts
                .values()
                .flat_map(|script| &script.commands)
                .find_map(|command| match &command.operation {
                    Operation::Each(each) => Some(&each.recipe),
                    _ => None,
                })
                .expect("actual inline iterator instruction");
            assert_eq!(
                native_compiled_each_storage(recipe.version),
                Storage::StackLists
            );
            let cursor = StackIteration::new(recipe, 3);
            let counts = obj::NativeObjectLifetime::retain(cursor._counts.as_ptr());
            let auxiliary = obj::NativeObjectLifetime::retain(cursor._auxiliary.as_ptr());
            for expected in 0..3 {
                assert_eq!(cursor.next(), Some(expected));
                for original in [counts.as_ptr(), auxiliary.as_ptr()] {
                    assert!(obj::allocation_is_live(original));
                    assert!(obj::obj_type_ptr(original).is_null());
                    assert_eq!(obj::internal_rep(original), 0);
                    assert!(obj::has_canonical_empty_string(original));
                }
            }
            assert_eq!(cursor.next(), None);
            drop(cursor);
            assert!(!obj::allocation_is_live(counts.as_ptr()));
            assert!(!obj::allocation_is_live(auxiliary.as_ptr()));
            drop(counts);
            drop(auxiliary);
        }
        assert_eq!(crate::counters::finalize(), 0);
        assert_eq!(crate::counters::double_free_count(), 0);
        assert!(!crate::counters::oom());
    }

    #[test]
    fn original_each_artifacts_match_all_95_native_execution_and_layout_windows() {
        for (engine, expected) in [
            (
                "tcl8.4",
                include_str!(
                    "../../../../../rust/tcl-registry/tests/data/native_each_try_compilation/8.4.20.tsv"
                ),
            ),
            (
                "tcl8.5",
                include_str!(
                    "../../../../../rust/tcl-registry/tests/data/native_each_try_compilation/8.5.19.tsv"
                ),
            ),
            (
                "tcl8.6",
                include_str!(
                    "../../../../../rust/tcl-registry/tests/data/native_each_try_compilation/8.6.18.tsv"
                ),
            ),
            (
                "tcl9.0",
                include_str!(
                    "../../../../../rust/tcl-registry/tests/data/native_each_try_compilation/9.0.4.tsv"
                ),
            ),
            (
                "tcl9.1",
                include_str!(
                    "../../../../../rust/tcl-registry/tests/data/native_each_try_compilation/9.1.0.tsv"
                ),
            ),
        ] {
            for fields in expected
                .lines()
                .skip(1)
                .take(19)
                .map(|row| tcl_test_support::fixture::tsv_fields(row).collect::<Vec<_>>())
            {
                crate::counters::reset();
                {
                    let case: usize = fields[0].parse().unwrap();
                    let (name, source) = original_sources::CASES[case];
                    let mut interp = super::super::tests::interpreter(engine);
                    let body = obj::Owned::fresh(obj::new_string_bytes(source));
                    interp.define_proc(b"p", Vec::new(), body.as_ptr());
                    let code = interp.eval_str(b"p");
                    assert!(
                        !interp.host_refusal_pending(),
                        "{engine}/{name}: {:?}",
                        interp.result_bytes()
                    );
                    assert_eq!(
                        code.as_int(),
                        fields[1].parse::<i64>().unwrap(),
                        "{engine}/{name}"
                    );
                    assert_eq!(interp.result_bytes(), decode(fields[2]), "{engine}/{name}");
                    let compiled_count = fields[4]
                        .split(',')
                        .filter(|instruction| {
                            instruction.ends_with(":foreach_start")
                                || instruction.ends_with(":foreach_start4")
                        })
                        .count();
                    if let Some(artifact) = cache(body.as_ptr()) {
                        let actual_count = artifact
                            .scripts
                            .values()
                            .flat_map(|script| &script.commands)
                            .filter(|command| matches!(command.operation, Operation::Each(_)))
                            .count();
                        assert_eq!(
                            actual_count, compiled_count,
                            "{engine}/{name}: genuine inline iterator"
                        );
                        let actual = artifact
                            .compiled_local_layout()
                            .unwrap()
                            .names
                            .iter()
                            .map(|name| {
                                name.as_ref()
                                    .map_or_else(Vec::new, |name| name.as_bytes().to_vec())
                            })
                            .collect::<Vec<_>>();
                        let expected = if fields[3].is_empty() {
                            Vec::new()
                        } else {
                            fields[3].split(',').map(decode).collect()
                        };
                        assert_eq!(
                            actual, expected,
                            "{engine}/{name}: actual named/anonymous local order"
                        );
                    } else {
                        assert_eq!(
                            compiled_count, 0,
                            "{engine}/{name}: compiled source must retain original artifact"
                        );
                    }
                }
                assert_eq!(
                    crate::counters::finalize(),
                    0,
                    "{engine}: native original owner leak"
                );
                assert_eq!(
                    crate::counters::double_free_count(),
                    0,
                    "{engine}: native original owner release"
                );
            }
        }
    }
}

#[cfg(test)]
mod original_counter_tests;
