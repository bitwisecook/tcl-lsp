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

//! `oo::singleton`, `oo::abstract` and `oo::configurable` (TIP 558), with the
//! classes that support them.

use tcl_core_types::OoId;

use super::helpers::{refuse_clone, refuse_destroy, singleton_new};
use super::slots::install_object;
use super::{date_installed_objects, oo_configure, Class, Method, NativeMethod};
use crate::interp::Interp;

/// What C installs a class with.
struct Installed {
    name: &'static str,
    /// The number of its namespace.
    number: u64,
    metaclass: bool,
    methods: &'static [(&'static [u8], NativeMethod, bool)],
    /// The factories of `oo::class` that it hides.
    unexported: &'static [&'static [u8]],
}

const SINGLETON: Installed = Installed {
    name: "::oo::singleton",
    number: 15,
    metaclass: true,
    methods: &[(b"new", singleton_new, true)],
    unexported: &[b"create", b"createWithNamespace"],
};
const SINGLETON_INSTANCE: Installed = Installed {
    name: "::oo::SingletonInstance",
    number: 16,
    metaclass: false,
    methods: &[
        (b"destroy", refuse_destroy, true),
        (b"<cloned>", refuse_clone, false),
    ],
    unexported: &[],
};
const ABSTRACT: Installed = Installed {
    name: "::oo::abstract",
    number: 17,
    metaclass: true,
    methods: &[],
    unexported: &[b"create", b"createWithNamespace", b"new"],
};
const SUPPORT: Installed = Installed {
    name: "::oo::configuresupport::configurable",
    number: 18,
    metaclass: false,
    methods: &[(b"configure", oo_configure, true)],
    unexported: &[],
};
const CONFIGURABLE: Installed = Installed {
    name: "::oo::configurable",
    number: 19,
    metaclass: true,
    methods: &[],
    unexported: &[],
};

pub(super) fn install(interp: &mut Interp) {
    install_class(interp, &SINGLETON);
    let instance = install_class(interp, &SINGLETON_INSTANCE);
    install_class(interp, &ABSTRACT);
    let support = install_class(interp, &SUPPORT);
    let configurable = install_class(interp, &CONFIGURABLE);
    {
        let mut oo = interp.oo.borrow_mut();
        oo.singleton_instance = instance;
        oo.configurable_support = support;
        oo.configurable_root = configurable;
        if let Some(class) = support.and_then(|class| oo.classes.get_mut(&class)) {
            class.def_ns = Some(b"::oo::configuresupport::configurableobject".to_vec());
        }
        if let Some(class) = configurable.and_then(|class| oo.classes.get_mut(&class)) {
            class.class_def_ns = Some(b"::oo::configuresupport::configurableclass".to_vec());
        }
    }
    date_installed_objects(interp);
}

fn install_class(interp: &mut Interp, installed: &Installed) -> Option<OoId> {
    let (object_root, class_root) = {
        let oo = interp.oo.borrow();
        (oo.object_root?, oo.class_root?)
    };
    let superclass = if installed.metaclass {
        class_root
    } else {
        object_root
    };
    let mut class = Class {
        supers: vec![superclass],
        ..Class::default()
    };
    for &(name, method, exported) in installed.methods {
        class.methods.insert(name.to_vec(), Method::Builtin(method));
        if !exported {
            class.unexported.insert(name.to_vec());
        }
    }
    let hidden = installed.unexported.iter();
    class.unexported.extend(hidden.map(|name| name.to_vec()));
    let object = install_object(interp, installed.name, class_root, installed.number);
    interp.oo.borrow_mut().classes.insert(object, class);
    Some(object)
}
