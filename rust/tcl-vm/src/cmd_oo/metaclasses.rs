//! The metaclasses `oo::abstract` and `oo::configurable` (TIP 558).

use tcl_runtime_api::OoId;

use super::define::{DefinitionNamespaces, Side};
use super::install_root_class;
use crate::interp::Vm;

/// The classes of [`bootstrap`] that others ask for.
#[derive(Default)]
pub(super) struct Metaclasses {
    /// `oo::configurable`.
    pub(super) configurable: Option<OoId>,
    /// `oo::configuresupport::configurable`, mixed into its instances.
    pub(super) support: Option<OoId>,
}

/// The methods C gives `oo::configuresupport::configurable`.
pub(super) const SUPPORT_METHODS: &[&str] = &["configure"];

pub(super) fn bootstrap(vm: &mut Vm) {
    let (object_root, class_root) = (vm.oo.object_root, vm.oo.class_root);
    let class = install_root_class(vm, "oo::abstract", "oo::abstract", class_root, 17);
    if let Some(class) = class.and_then(|class| vm.oo.classes.get_mut(&class)) {
        let factories = ["create", "createWithNamespace", "new"];
        class.unexported.extend(factories.map(str::to_owned));
    }

    let identity = "oo::configurable";
    let support = "oo::configuresupport::configurable";
    let support = install_root_class(vm, support, identity, object_root, 18);
    let configurable = install_root_class(vm, identity, identity, class_root, 19);
    for (class, side) in [(support, Side::Object), (configurable, Side::Class)] {
        if let Some(class) = class.and_then(|class| vm.oo.classes.get_mut(&class)) {
            class.definition_namespaces = DefinitionNamespaces::configurable(side);
        }
    }
    vm.oo.metaclasses = Metaclasses {
        configurable,
        support,
    };
}
