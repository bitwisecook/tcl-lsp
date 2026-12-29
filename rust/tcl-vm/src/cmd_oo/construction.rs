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

//! Creating objects and classes: the `create`/`new` factory, the constructor chain and `oo::class create`.

use super::definition::definition_script_completion;
use super::destruction::{OriginalConstructedRecord, finish_failed_constructor};
use super::method_invocation::{original_call_words, run_step};
use super::{
    Class, Step, display_oo_bytes, err_code, err_code_bytes, foundation_object, native_context,
    native_method_cache, original_name_operands,
};
use crate::command::Command;
use crate::exec::{CommandEntry, SuspendedCommand};
use crate::interp::oo_cleanup::SavedOriginalOoCleanup;
use crate::interp::{CommandSidecarKey, Vm, ok};
use crate::value::Value;
use tcl_core_types::NameBytes;
use tcl_native_model::native_tcloo_method_definition::NativeTclooMethodReportRole;
use tcl_runtime_api::{Code, CommandSlot, Completion, Namespaces, OoId};

// Object / class creation.

/// How a class names the object it makes.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Naming {
    /// `create objectName ?arg …?`
    Named,
    /// `createWithNamespace objectName namespaceName ?arg …?`
    WithNamespace,
    /// `new ?arg …?`: the command is named after the object's namespace.
    Anonymous,
}

/// The names a caller chose for an object about to be made.
struct Declaration {
    /// Its command, or after its namespace.
    command: Option<Vec<u8>>,
    /// The absolute name of its namespace, or the next unused `oo::ObjN`.
    namespace: Option<String>,
}

/// The `create`, `createWithNamespace` and `new` methods of a class.
/// `call_words` are the words the caller used to reach the factory, such as
/// `C create` or `next`, for `wrong # args` usage.
pub(super) fn factory(
    vm: &mut Vm,
    class_key: OoId,
    call_words: &[Value],
    naming: Naming,
    args: &[Value],
) -> Completion<Value> {
    original_name_operands::run(vm, Some((true, class_key)), |vm, original_names| {
        let (named, formals): (usize, &[u8]) = match naming {
            Naming::Anonymous => (0, b""),
            Naming::Named => (1, b" objectName ?arg ...?"),
            Naming::WithNamespace => (2, b" objectName namespaceName ?arg ...?"),
        };
        if args.len() < named {
            let mut usage = match vm.native_argument_usage_header(call_words) {
                Ok(header) => header,
                Err(completion) => return completion,
            };
            usage.extend_from_slice(formals);
            return crate::command::native_wrong_args_bytes(vm, &usage);
        }
        let (chosen, ctor_args) = args.split_at(named);
        let mut written = Vec::with_capacity(named);
        for (name, kind) in chosen.iter().zip(["object", "namespace"]) {
            let bytes = match original_names.read(vm, name) {
                Ok(bytes) => bytes,
                Err(error) => return crate::command::completion_from_cmd_error(vm, error),
            };
            if bytes.is_empty() {
                return err_code(
                    format!("{kind} name must not be empty"),
                    &["TCL", "OO", "EMPTY_NAME"],
                );
            }
            written.push(bytes.to_vec());
        }
        let mut written = written.into_iter();
        let declaration = declare(vm, written.next(), written.next());
        let ctor_usage: Vec<Value> = call_words.iter().chain(chosen).cloned().collect();
        let ctor_identity = original_call_words(call_words.iter().chain(args));
        oo_new(
            vm,
            class_key,
            &declaration,
            ctor_args,
            &ctor_usage,
            ctor_identity,
        )
    })
}

fn declare(vm: &Vm, command: Option<Vec<u8>>, namespace: Option<Vec<u8>>) -> Declaration {
    let namespace = namespace.map(|written| {
        let absolute = if tcl_syntax::naming::is_absolute_bytes(&written) {
            written
        } else {
            let holder = Namespaces::name_bytes(vm, vm.current_ns_id());
            tcl_syntax::naming::rooted_member_key_bytes(&holder, &written)
        };
        String::from_utf8_lossy(&absolute).into_owned()
    });
    Declaration { command, namespace }
}

/// The identity of the next object, which also numbers its `oo::ObjN`
/// namespace: numbers whose namespace a script has taken are passed over.
pub(super) fn next_identity(vm: &mut Vm) -> (OoId, String) {
    loop {
        vm.oo.counter += 1;
        let name = format!("oo::Obj{}", vm.oo.counter);
        if !vm.namespace_exists(&name) {
            return (OoId(vm.oo.counter), name);
        }
    }
}

/// Where the command `name` of a new object goes, if nothing is there.
fn free_command_slot(
    vm: &mut Vm,
    name: &[u8],
) -> Result<CommandSlot<NameBytes>, Completion<Value>> {
    let slot = vm
        .native_object_publication_slot(name)
        .map_err(|error| vm.refuse_host_command(error.to_string()))?;
    let occupied = vm
        .command_at_exact_slot_checked(&slot, true)
        .map_err(|error| vm.refuse_host_command(error.to_string()))?;
    if occupied.is_none() {
        return Ok(slot);
    }
    let message = vm
        .name_policy_protocol()
        .and_then(|policy| policy.recipe().oo_object_collision_message(name).ok());
    Err(match message {
        Some(message) => err_code_bytes(&message, &["TCL", "OO", "OVERWRITE_OBJECT"]),
        None => vm.refuse_host_command("TclOO object collision naming issuer".into()),
    })
}

/// Publish an object of `class_key` without running a constructor. An instance
/// of a metaclass, one descended from `oo::class`, is itself a class.
fn publish(
    vm: &mut Vm,
    class_key: OoId,
    declaration: &Declaration,
) -> Result<OoId, Completion<Value>> {
    let written = match &declaration.command {
        Some(command) => Some(free_command_slot(vm, command)?),
        None => None,
    };
    let written_namespace = match &declaration.namespace {
        Some(name) => {
            let present =
                Namespaces::find_namespace_bytes_checked(vm, vm.current_ns_id(), name.as_bytes())
                    .map_err(|error| crate::command::completion_from_cmd_error(vm, error.into()))?;
            if present.is_some() {
                return Err(err_code(
                    format!("can't create namespace \"{name}\": already exists"),
                    &["TCL", "OPERATION", "NAMESPACE", "CREATEEXISTING"],
                ));
            }
            let token = vm.definition_namespace_token(name);
            Some(String::from_utf8_lossy(vm.ns_name_bytes(token).as_bytes()).into_owned())
        }
        None => None,
    };
    let (object, fresh) = next_identity(vm);
    let namespace = written_namespace.unwrap_or(fresh);
    let slot = if let Some(slot) = written {
        slot
    } else {
        let name = tcl_syntax::naming::root_unrooted_key(&namespace);
        free_command_slot(vm, name.as_bytes())?
    };
    let display = NameBytes::from(vm.command_slot_display_bytes(&slot));
    vm.oo.names.insert(object, display);
    let lineage = vm.oo.class_linear_of(class_key);
    let descends_from =
        |root: Option<OoId>| root.is_some() && lineage.iter().any(|s| Some(s.provider) == root);
    if descends_from(vm.oo.class_root) {
        let configurable = descends_from(vm.oo.configurable_root);
        let class = Class {
            supers: vm.oo.object_root.into_iter().collect(),
            mixins: vm
                .oo
                .configurable_support
                .filter(|_| configurable)
                .into_iter()
                .collect(),
            configurable,
            ..Class::default()
        };
        vm.oo.classes.insert(object, class);
    }
    vm.oo.objects.insert(
        object,
        foundation_object(class_key, namespace.clone(), object),
    );
    vm.activate_namespace_written(&tcl_syntax::naming::root_unrooted_key(&namespace));
    native_context::install_object_helpers(vm, object);
    let command_key = vm.register_command_in_slot(slot, Command::Object(object));
    vm.oo
        .command_keys
        .insert(object, CommandSidecarKey::visible(command_key));
    Ok(object)
}

/// Make an object of `class_key` named `command`, or after its namespace, for
/// a caller that fills it in rather than running a constructor.
pub(super) fn allocate_object(
    vm: &mut Vm,
    class_key: OoId,
    command: Option<Vec<u8>>,
    namespace: Option<Vec<u8>>,
) -> Result<OoId, Completion<Value>> {
    let declaration = declare(vm, command, namespace);
    publish(vm, class_key, &declaration)
}

/// Create an instance of `class_key` and run its constructor chain. On a
/// constructor error the half-built object is torn down and the error
/// re-raised.
fn oo_new(
    vm: &mut Vm,
    class_key: OoId,
    declaration: &Declaration,
    ctor_args: &[Value],
    ctor_usage: &[Value],
    ctor_identity: Vec<Value>,
) -> Completion<Value> {
    let object_id = match publish(vm, class_key, declaration) {
        Ok(object) => object,
        Err(completion) => return completion,
    };

    // Constructor chain: classes in the linearisation with a constructor,
    // most-derived first.
    let chain: Vec<Step> = vm
        .oo
        .class_linear_of(class_key)
        .into_iter()
        .filter(|s| {
            vm.oo
                .classes
                .get(&s.provider)
                .is_some_and(|c| c.constructor.is_some())
        })
        .collect();
    let chain: native_method_cache::ReachedMethodChain = native_method_cache::retain_owners(
        &vm.oo,
        chain,
        "",
        NativeTclooMethodReportRole::Constructor,
    )
    .into();
    let chain = chain.with_report_role(NativeTclooMethodReportRole::Constructor);
    let construction = crate::interp::oo_cleanup::OriginalOoCleanup::enter(vm);
    let original_record = OriginalConstructedRecord::capture(&vm.oo, object_id);
    if !chain.is_empty() {
        let res = run_step(
            vm,
            object_id,
            &chain,
            0,
            String::new(),
            ctor_args,
            false,
            Value::from_native_string_bytes(display_oo_bytes(vm, object_id)),
            ctor_usage,
            ctor_identity,
        );
        drop(chain);
        return vm.suspend_command(
            res,
            Box::new(SuspendedConstruction {
                object: object_id,
                record: original_record,
                owner: construction.saved(),
            }),
        );
    }
    let result = ok(native_context::object_name(vm, object_id));
    construction.finish_completion(vm, result)
}

/// An object whose constructor is running.
struct SuspendedConstruction {
    object: OoId,
    record: OriginalConstructedRecord,
    owner: SavedOriginalOoCleanup,
}

impl SuspendedCommand for SuspendedConstruction {
    fn settle(self: Box<Self>, vm: &mut Vm, completion: Completion<Value>) -> CommandEntry {
        let construction = self.owner.attach(vm);
        if let Err(error) = construction.check(vm) {
            crate::interp::oo_cleanup::retain_error(vm, &error);
        }
        if (!completion.code.is_ok() && completion.code != Code::Return)
            || construction.check(vm).is_err()
        {
            return finish_failed_constructor(
                vm,
                self.object,
                &self.record,
                &construction,
                completion,
            )
            .into();
        }
        let result = if vm
            .oo
            .objects
            .get(&self.object)
            .is_none_or(|object| object.destroyed)
        {
            err_code("object deleted in constructor", &["TCL", "OO", "STILLBORN"])
        } else {
            ok(native_context::object_name(vm, self.object))
        };
        construction.finish_completion(vm, result).into()
    }

    fn abandon(self: Box<Self>, vm: &mut Vm) {
        let construction = self.owner.attach(vm);
        let abandoned = finish_failed_constructor(
            vm,
            self.object,
            &self.record,
            &construction,
            ok(Value::empty()),
        );
        drop(abandoned);
    }

    fn discard_parked(self: Box<Self>, vm: &mut Vm) {
        self.abandon(vm);
    }
}

pub(super) fn evaluate_class_definition(
    vm: &mut Vm,
    class_id: OoId,
    body: &Value,
) -> Completion<Value> {
    original_name_operands::run(vm, Some((true, class_id)), |vm, original_names| {
        let argv = vec![
            vm.oo
                .define_name
                .as_ref()
                .expect("native OO Foundation define head")
                .clone(),
            native_context::object_name(vm, class_id),
            body.clone(),
        ];
        let definition = match native_context::enter_definition(vm, true, class_id, argv) {
            Ok(definition) => definition,
            Err(completion) => return completion,
        };
        let res = original_names.in_current_frame(vm, |vm, original_names| {
            let source = match original_names.read(vm, body) {
                Ok(bytes) => tcl_lexer::SourceImage::native(bytes.as_ref()),
                Err(error) => {
                    return crate::command::completion_from_cmd_error(vm, error);
                }
            };
            // C hands the body to `oo::define`, which reads the line of word 2
            // of the command that was written: usually the class name.
            let frame = vm
                .command_frame
                .as_ref()
                .and_then(|frame| frame.literal_argument_at_index(vm.lexer_config(), 2, 4))
                .into();
            let reached = vm.evaluating_at(frame, |vm| {
                vm.eval_source_image_at_internal(&source, body.source_location())
            });
            definition_script_completion(vm, &definition, reached)
        });
        definition.finish(vm, res)
    })
}
