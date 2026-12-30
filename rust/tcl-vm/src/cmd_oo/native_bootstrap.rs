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

//! Actual bootstrap allocations and passive same-entry `TclOO` observations.
use super::{
    BTreeSet, Class, Command, CommandSidecarKey, Method, MethodParameters, NameBytes, NsId, OoId,
    Rc, Value, Vm, foundation_object, native_context, native_method_cache,
};
use tcl_dialect::TclVersion;
use tcl_native_model::native_tcloo_bootstrap as bootstrap;
use tcl_runtime_api::{
    NativeCompilationEntry,
    native_oo::{
        NativeOoBootstrapRole, NativeOoClassInventory, NativeOoClassObservation,
        NativeOoIntrinsicMethod, NativeOoLifecycleObservation, NativeOoMethodObservation,
        NativeOoSlotMethod,
    },
};

fn intrinsic(role: NativeOoIntrinsicMethod, public: bool) -> Method {
    Method {
        parameters: MethodParameters {
            values: Vec::new(),
            has_args: true,
        },
        compiled_body: None,
        body_src: Value::empty(),
        body_location: None,
        forward: None,
        property: None,
        intrinsic: Some(role),
        visibility_only: false,
        exported: public,
        private: false,
    }
}

/// The `<cloned>` method of `oo::object`: a script in 8.6, native from 9.0.
fn object_cloned_method(vm: &Vm) -> Method {
    let mut method = intrinsic(NativeOoIntrinsicMethod::ObjectCloned, false);
    if let Some(body) = bootstrap::object_cloned_body(vm.actual_native_invocation_dialect()) {
        method.intrinsic = None;
        method.body_src = Value::string(body);
        method.parameters = MethodParameters {
            values: vec![crate::command::Param {
                name: NameBytes::from(bootstrap::OBJECT_CLONED_PARAMETERS),
                default: None,
            }],
            has_args: false,
        };
    }
    method
}

/// A record that changes a method's visibility and runs nothing.
fn visibility_record() -> Method {
    let mut record = intrinsic(NativeOoIntrinsicMethod::Create, false);
    record.intrinsic = None;
    record.visibility_only = true;
    record
}

fn install_method(vm: &mut Vm, class: OoId, name: &[u8], method: Method) {
    let key = vm.oo.intern_method_key(NameBytes::from(name));
    if let Some(class) = vm.oo.classes.get_mut(&class) {
        class.methods.insert(key, method);
    }
}

fn unexport_methods(vm: &mut Vm, class: OoId, names: &[&str]) {
    for name in names {
        let key = vm.oo.intern_method_key(NameBytes::from(*name));
        if let Some(class) = vm.oo.classes.get_mut(&class) {
            if !class.methods.contains_key(&key) {
                class.methods.insert(key.clone(), visibility_record());
            }
            class.unexported.insert(key);
        }
    }
}

/// Publish a stock class, made by `oo::class`, under `command`.
fn install_class(vm: &mut Vm, command: &str, class: Class) -> Option<OoId> {
    let (id, namespace) = super::construction::next_identity(vm);
    install_class_as(vm, command, class, id, namespace)
}

fn install_class_as(
    vm: &mut Vm,
    command: &str,
    class: Class,
    id: OoId,
    namespace: String,
) -> Option<OoId> {
    let class_root = vm.oo.class_root?;
    vm.oo.names.insert(id, NameBytes::from(command));
    vm.oo.classes.insert(id, class);
    vm.declare_namespace_key(&namespace);
    vm.oo
        .objects
        .insert(id, foundation_object(class_root, namespace, id));
    native_context::install_object_helpers(vm, id);
    let key = vm
        .register_command(command, Command::Object(id))
        .into_key()?;
    vm.oo
        .command_keys
        .insert(id, CommandSidecarKey::visible(key));
    vm.declare_registry_object_root(command);
    Some(id)
}

/// `oo::singleton` and the class its instances mix in to refuse deletion.
fn install_singleton(vm: &mut Vm, object_root: OoId, class_root: OoId) {
    let superclass = |class| Class {
        supers: vec![class],
        ..Class::default()
    };
    if let Some(singleton) = install_class(vm, "oo::singleton", superclass(class_root)) {
        let new = intrinsic(NativeOoIntrinsicMethod::SingletonNew, true);
        install_method(vm, singleton, b"new", new);
        unexport_methods(vm, singleton, &["create", "createWithNamespace"]);
    }
    let guard = install_class(vm, "oo::SingletonInstance", superclass(object_root));
    vm.oo.singleton_instance = guard;
    if let Some(guard) = guard {
        let destroy = intrinsic(NativeOoIntrinsicMethod::SingletonInstanceDestroy, true);
        install_method(vm, guard, b"destroy", destroy);
        let cloned = intrinsic(NativeOoIntrinsicMethod::SingletonInstanceCloned, false);
        install_method(vm, guard, b"<cloned>", cloned);
    }
}

/// `oo::Slot`, the class behind the list-valued definition commands.
fn install_slot(vm: &mut Vm, object_root: OoId, version: TclVersion) {
    let class = Class {
        supers: vec![object_root],
        ..Class::default()
    };
    let Some(slot) = install_class(vm, "oo::Slot", class) else {
        return;
    };
    let mut methods = vec![
        ("-append", NativeOoSlotMethod::Append, true),
        ("-clear", NativeOoSlotMethod::Clear, true),
        ("-set", NativeOoSlotMethod::Set, true),
        ("Get", NativeOoSlotMethod::Unimplemented, false),
        ("Set", NativeOoSlotMethod::Unimplemented, false),
        ("unknown", NativeOoSlotMethod::Unknown, false),
    ];
    if version >= TclVersion::V9_0 {
        methods.extend([
            ("-appendifnew", NativeOoSlotMethod::AppendIfNew, true),
            ("-prepend", NativeOoSlotMethod::Prepend, true),
            ("-remove", NativeOoSlotMethod::Remove, true),
            ("Resolve", NativeOoSlotMethod::Resolve, false),
        ]);
    }
    for (name, role, public) in methods {
        let method = intrinsic(NativeOoIntrinsicMethod::Slot(role), public);
        install_method(vm, slot, name.as_bytes(), method);
    }
    let mut default = intrinsic(NativeOoIntrinsicMethod::Create, false);
    default.intrinsic = None;
    default.forward = Some(vec![Value::string("my"), Value::string("-append")]);
    install_method(vm, slot, b"--default-operation", default);
    unexport_methods(vm, slot, &["destroy"]);
}

/// Seed `oo::object` and `oo::class`, each a class and an instance of the
/// second, then the classes built on them, in the order that numbers them.
pub(super) fn install(vm: &mut Vm) {
    let (object_root, object_namespace) = super::construction::next_identity(vm);
    let (class_root, class_namespace) = super::construction::next_identity(vm);
    vm.oo.object_root = Some(object_root);
    vm.oo.class_root = Some(class_root);
    let class = Class {
        supers: vec![object_root],
        ..Class::default()
    };
    install_class_as(
        vm,
        "oo::object",
        Class::default(),
        object_root,
        object_namespace,
    );
    install_class_as(vm, "oo::class", class, class_root, class_namespace);
    let destroy = vm
        .oo
        .intern_method_key(NameBytes::from(b"destroy".as_slice()));
    vm.oo
        .classes
        .get_mut(&object_root)
        .unwrap()
        .methods
        .insert(destroy, intrinsic(NativeOoIntrinsicMethod::Destroy, true));
    let class_ns = vm.definition_namespace_token("::oo::define");
    let object_ns = vm.definition_namespace_token("::oo::objdefine");
    vm.oo
        .classes
        .get_mut(&object_root)
        .unwrap()
        .object_definition_namespace = Some(object_ns);
    let class = vm.oo.classes.get_mut(&class_root).unwrap();
    class.definition_namespace = Some(class_ns);
    class
        .constructor
        .install(intrinsic(NativeOoIntrinsicMethod::ClassConstructor, false));
    for (name, role) in [
        (b"create".as_slice(), NativeOoIntrinsicMethod::Create),
        (b"new".as_slice(), NativeOoIntrinsicMethod::New),
        (
            b"createWithNamespace".as_slice(),
            NativeOoIntrinsicMethod::CreateWithNamespace,
        ),
    ] {
        let name = vm.oo.intern_method_key(NameBytes::from(name));
        vm.oo.classes.get_mut(&class_root).unwrap().methods.insert(
            name,
            intrinsic(role, role != NativeOoIntrinsicMethod::CreateWithNamespace),
        );
    }
    let version = vm.actual_native_invocation_dialect().tcl_version;
    let cloned = object_cloned_method(vm);
    install_method(vm, object_root, b"<cloned>", cloned);
    if version.is_some_and(|version| version >= TclVersion::V9_0) {
        let cloned = intrinsic(NativeOoIntrinsicMethod::ClassCloned, false);
        install_method(vm, class_root, b"<cloned>", cloned);
    }
    let new = vm.oo.intern_method_key(NameBytes::from(b"new".as_slice()));
    let visibility = visibility_record();
    let class_object = vm.oo.objects.get_mut(&class_root).unwrap();
    class_object.methods.insert(new.clone(), visibility);
    class_object.unexported.insert(new);
    if let Some(version) = version.filter(|version| *version >= TclVersion::V8_6) {
        install_slot(vm, object_root, version);
        // The definition slots, which are commands here, are numbered objects.
        vm.oo.counter += if version >= TclVersion::V9_0 { 11 } else { 7 };
    }
    if version.is_some_and(|version| version >= TclVersion::V9_0) {
        install_singleton(vm, object_root, class_root);
        install_abstract_class(vm, class_root);
        install_configurable_support(vm, object_root, class_root, class_ns, object_ns);
    }
}

fn install_abstract_class(vm: &mut Vm, class_root: OoId) {
    let Some(recipe) =
        tcl_native_model::native_tcloo_bootstrap::NativeAbstractClassBootstrap::select(
            vm.actual_native_invocation_dialect(),
        )
    else {
        return;
    };
    let class = Class {
        supers: vec![class_root],
        ..Class::default()
    };
    if let Some(class) = install_class(vm, recipe.canonical_command(), class) {
        unexport_methods(vm, class, recipe.unexported_instance_methods());
    }
}

fn install_configurable_support(
    vm: &mut Vm,
    object_root: OoId,
    class_root: OoId,
    class_ns: NsId,
    object_ns: NsId,
) {
    let cfg_class_ns = vm.definition_namespace_token("::oo::configuresupport::configurableclass");
    let cfg_object_ns = vm.definition_namespace_token("::oo::configuresupport::configurableobject");
    for (namespace, parent) in [(cfg_class_ns, class_ns), (cfg_object_ns, object_ns)] {
        vm.push_ns_token(vm.namespace_object_bytes(namespace), namespace);
        vm.ns_path_set(vec![parent]);
        vm.pop_ns();
    }
    let class = Class {
        supers: vec![object_root],
        definition_namespace: Some(cfg_class_ns),
        object_definition_namespace: Some(cfg_object_ns),
        ..Class::default()
    };
    let support = install_class(vm, "oo::configuresupport::configurable", class);
    vm.oo.configurable_support = support;
    if let Some(support) = support {
        let configure = intrinsic(NativeOoIntrinsicMethod::Configure, true);
        install_method(vm, support, b"configure", configure);
    }
    // `oo::configurable` makes classes with a `property` definition command,
    // whose instances have a `configure` method.
    let mut class = Class {
        supers: vec![class_root],
        definition_namespace: Some(cfg_class_ns),
        ..Class::default()
    };
    class.constructor.install(intrinsic(
        NativeOoIntrinsicMethod::ConfigurableConstructor,
        false,
    ));
    vm.oo.configurable_root = install_class(vm, "oo::configurable", class);
}

pub(super) fn definition_namespace(vm: &Vm, target: OoId, class: bool) -> Option<NsId> {
    let maker = vm.oo.objects.get(&target)?.class;
    vm.oo.class_linear_of(maker).iter().find_map(|step| {
        let provider = vm.oo.classes.get(&step.provider)?;
        if class {
            provider.definition_namespace
        } else {
            provider.object_definition_namespace
        }
    })
}

fn observed_method(
    vm: &Vm,
    name: Option<&str>,
    owner: &native_method_cache::MethodOwner,
) -> NativeOoMethodObservation {
    let method = owner.borrow();
    NativeOoMethodObservation {
        name: name.map(|name| NameBytes::from(vm.oo.method_name_bytes(name))),
        allocation: u64::try_from(Rc::as_ptr(owner).addr())
            .expect("method allocation identity fits u64"),
        visibility_only: method.visibility_only,
        intrinsic: method.intrinsic,
        public: method.exported,
        private: method.private,
    }
}
fn lifecycle(vm: &Vm, slot: &native_method_cache::MethodSlot) -> NativeOoLifecycleObservation {
    slot.owner()
        .map_or(NativeOoLifecycleObservation::Absent, |owner| {
            NativeOoLifecycleObservation::Present(observed_method(vm, None, &owner))
        })
}
fn methods(vm: &Vm, table: &native_method_cache::MethodTable) -> Vec<NativeOoMethodObservation> {
    table
        .iter()
        .map(|(name, owner)| observed_method(vm, Some(name), owner))
        .collect()
}
fn names(vm: &Vm, values: &BTreeSet<String>) -> Vec<NameBytes> {
    values
        .iter()
        .map(|name| NameBytes::from(vm.oo.method_name_bytes(name)))
        .collect()
}

pub(super) fn capture(vm: &Vm, entry: &NativeCompilationEntry) -> Option<NativeOoClassInventory> {
    let version = vm.actual_native_string_protocol()?.tcl_version()?;
    if version < tcl_dialect::TclVersion::V8_6 || !entry.closed {
        return None;
    }
    let mut classes = Vec::new();
    for (&id, class) in &vm.oo.classes {
        if version < tcl_dialect::TclVersion::V9_0
            && (Some(id) == vm.oo.configurable_root || Some(id) == vm.oo.configurable_support)
        {
            continue;
        }
        let object = vm.oo.objects.get(&id)?;
        let CommandSidecarKey::Visible(key) = vm.oo.command_keys.get(&id)? else {
            return None;
        };
        let binding =
            vm.native_compilation_binding(key, &Command::Object(id), entry.interpreter)?;
        let Some(current) = entry.commands.iter().find(|candidate| {
            candidate.token == binding.token
                && candidate.implementation_generation == binding.implementation_generation
        }) else {
            continue;
        };
        let namespace = entry
            .retained_namespace_context(u64::from(object.namespace_token?.0))
            .ok()?;
        let definition = |token: Option<NsId>| -> Option<
            Option<tcl_runtime_api::native_compilation::NativeNamespaceContext>,
        > {
            match token {
                None => Some(None),
                Some(token) => Some(Some(
                    entry.retained_namespace_context(u64::from(token.0)).ok()?,
                )),
            }
        };
        let bootstrap_role = if Some(id) == vm.oo.object_root {
            Some(NativeOoBootstrapRole::ObjectRoot)
        } else if Some(id) == vm.oo.class_root {
            Some(NativeOoBootstrapRole::ClassFactory)
        } else if Some(id) == vm.oo.configurable_root {
            Some(NativeOoBootstrapRole::ConfigurableFactory)
        } else if Some(id) == vm.oo.configurable_support {
            Some(NativeOoBootstrapRole::ConfigurableSupport)
        } else {
            None
        };
        let (foundation_epoch, dispatch_epoch) = vm.oo.native_methods.observation_epochs(id);
        classes.push(NativeOoClassObservation {
            object: id.0,
            creation: object.creation_id,
            bootstrap_role,
            command_token: current.token,
            implementation_generation: current.implementation_generation,
            foundation_epoch,
            dispatch_epoch,
            maker: object.class.0,
            superclasses: class.supers.iter().map(|id| id.0).collect(),
            class_mixins: class.mixins.iter().map(|id| id.0).collect(),
            object_mixins: object.mixins.iter().map(|id| id.0).collect(),
            class_filters: Some(class.filters.clone()),
            object_filters: Some(object.filters.clone()),
            namespace,
            class_definition_namespace: definition(class.definition_namespace)?,
            object_definition_namespace: definition(class.object_definition_namespace)?,
            constructor: lifecycle(vm, &class.constructor),
            destructor: lifecycle(vm, &class.destructor),
            class_exported: names(vm, &class.exported),
            class_unexported: names(vm, &class.unexported),
            object_exported: names(vm, &object.exported),
            object_unexported: names(vm, &object.unexported),
            class_methods: methods(vm, &class.methods),
            object_methods: methods(vm, &object.methods),
        });
    }
    Some(NativeOoClassInventory {
        interpreter: entry.interpreter,
        epoch: entry.epoch,
        classes,
    })
}
