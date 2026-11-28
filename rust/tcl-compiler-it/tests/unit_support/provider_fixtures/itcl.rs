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

//! Itcl 4.3.2 (9098b1d7) recipe measured on C Tcl 8.6.18, 9.0.4 and 9.1.0.
//! Only inspected factory compiler hooks are stamped; private dependencies
//! remain exact installed lookup prerequisites, not execution permissions.

use tcl_compiler::command_binding::{TrustedCommandLookup, TrustedPackageLoader};
use tcl_runtime_api::native_compilation::NativeCompilerHookPresence;

const COMMANDS: &[&str] = &[
    "::itcl::Root",
    "::itcl::addcomponent",
    "::itcl::adddelegatedmethod",
    "::itcl::adddelegatedoption",
    "::itcl::addobjectoption",
    "::itcl::addoption",
    "::itcl::body",
    "::itcl::builtin::Info",
    "::itcl::builtin::Info::args",
    "::itcl::builtin::Info::body",
    "::itcl::builtin::Info::class",
    "::itcl::builtin::Info::classoptions",
    "::itcl::builtin::Info::component",
    "::itcl::builtin::Info::components",
    "::itcl::builtin::Info::context",
    "::itcl::builtin::Info::default",
    "::itcl::builtin::Info::delegated",
    "::itcl::builtin::Info::delegated::method",
    "::itcl::builtin::Info::delegated::methods",
    "::itcl::builtin::Info::delegated::option",
    "::itcl::builtin::Info::delegated::options",
    "::itcl::builtin::Info::delegated::typemethod",
    "::itcl::builtin::Info::delegated::typemethods",
    "::itcl::builtin::Info::delegated::unknown",
    "::itcl::builtin::Info::extendedclass",
    "::itcl::builtin::Info::function",
    "::itcl::builtin::Info::heritage",
    "::itcl::builtin::Info::hulltype",
    "::itcl::builtin::Info::hulltypes",
    "::itcl::builtin::Info::inherit",
    "::itcl::builtin::Info::instances",
    "::itcl::builtin::Info::method",
    "::itcl::builtin::Info::methods",
    "::itcl::builtin::Info::option",
    "::itcl::builtin::Info::options",
    "::itcl::builtin::Info::type",
    "::itcl::builtin::Info::typemethod",
    "::itcl::builtin::Info::typemethods",
    "::itcl::builtin::Info::types",
    "::itcl::builtin::Info::typevariable",
    "::itcl::builtin::Info::typevars",
    "::itcl::builtin::Info::unknown",
    "::itcl::builtin::Info::variable",
    "::itcl::builtin::Info::variables",
    "::itcl::builtin::Info::vars",
    "::itcl::builtin::Info::widget",
    "::itcl::builtin::Info::widgetadaptor",
    "::itcl::builtin::Info::widgetadaptors",
    "::itcl::builtin::Info::widgetclasses",
    "::itcl::builtin::Info::widgets",
    "::itcl::builtin::addoptioncomponent",
    "::itcl::builtin::callinstance",
    "::itcl::builtin::cget",
    "::itcl::builtin::chain",
    "::itcl::builtin::classunknown",
    "::itcl::builtin::configure",
    "::itcl::builtin::createhull",
    "::itcl::builtin::destroy",
    "::itcl::builtin::getinstancevar",
    "::itcl::builtin::ignorecomponentoption",
    "::itcl::builtin::ignoreoptioncomponent",
    "::itcl::builtin::info",
    "::itcl::builtin::installcomponent",
    "::itcl::builtin::isa",
    "::itcl::builtin::itcl_hull",
    "::itcl::builtin::itcl_initoptions",
    "::itcl::builtin::keepcomponentoption",
    "::itcl::builtin::mymethod",
    "::itcl::builtin::myproc",
    "::itcl::builtin::mytypemethod",
    "::itcl::builtin::mytypevar",
    "::itcl::builtin::myvar",
    "::itcl::builtin::renameoptioncomponent",
    "::itcl::builtin::setget",
    "::itcl::builtin::setupcomponent",
    "::itcl::builtin::unknown",
    "::itcl::class",
    "::itcl::clazz",
    "::itcl::code",
    "::itcl::configbody",
    "::itcl::delete",
    "::itcl::delete_helper",
    "::itcl::ensemble",
    "::itcl::extendedclass",
    "::itcl::filter",
    "::itcl::find",
    "::itcl::forward",
    "::itcl::import::stub",
    "::itcl::internal::commands::checksetitclhull",
    "::itcl::internal::commands::ensembles::1::classes",
    "::itcl::internal::commands::ensembles::1::objects",
    "::itcl::internal::commands::ensembles::2::class",
    "::itcl::internal::commands::ensembles::2::ensemble",
    "::itcl::internal::commands::ensembles::2::object",
    "::itcl::internal::commands::ensembles::3::class",
    "::itcl::internal::commands::ensembles::3::object",
    "::itcl::internal::commands::ensembles::4::add",
    "::itcl::internal::commands::ensembles::4::delete",
    "::itcl::internal::commands::ensembles::5::add",
    "::itcl::internal::commands::ensembles::5::delete",
    "::itcl::internal::commands::ensembles::6::add",
    "::itcl::internal::commands::ensembles::6::delete",
    "::itcl::internal::commands::ensembles::7::create",
    "::itcl::internal::commands::ensembles::7::exists",
    "::itcl::internal::commands::ensembles::8::method",
    "::itcl::internal::commands::ensembles::8::option",
    "::itcl::internal::commands::ensembles::8::typemethod",
    "::itcl::internal::commands::ensembles::unknown",
    "::itcl::internal::commands::genericclass",
    "::itcl::internal::commands::sethullwindowname",
    "::itcl::is",
    "::itcl::local",
    "::itcl::mixin",
    "::itcl::nwidget",
    "::itcl::parser::common",
    "::itcl::parser::component",
    "::itcl::parser::constructor",
    "::itcl::parser::delegate",
    "::itcl::parser::destructor",
    "::itcl::parser::filter",
    "::itcl::parser::forward",
    "::itcl::parser::handleClass",
    "::itcl::parser::hulltype",
    "::itcl::parser::inherit",
    "::itcl::parser::method",
    "::itcl::parser::methodvariable",
    "::itcl::parser::mixin",
    "::itcl::parser::option",
    "::itcl::parser::private",
    "::itcl::parser::proc",
    "::itcl::parser::protected",
    "::itcl::parser::public",
    "::itcl::parser::typecomponent",
    "::itcl::parser::typeconstructor",
    "::itcl::parser::typemethod",
    "::itcl::parser::typevariable",
    "::itcl::parser::variable",
    "::itcl::parser::widgetclass",
    "::itcl::scope",
    "::itcl::setcomponent",
    "::itcl::type",
    "::itcl::widget",
    "::itcl::widgetadaptor",
];

pub fn attest(loader: &mut TrustedPackageLoader, version: tcl_dialect::TclVersion) {
    loader.command_surface = COMMANDS.iter().map(|name| (*name).to_owned()).collect();
    if version >= tcl_dialect::TclVersion::V9_0 {
        loader.command_surface.push("::itcl::build-info".to_owned());
    }
    loader.compiler_hooks.insert(
        "::itcl::class".to_owned(),
        NativeCompilerHookPresence::Absent,
    );
    loader.definition_dispatchers.insert((
        "::itcl::class".to_owned(),
        tcl_registry::definer::DefinitionDispatcher::ItclClass,
    ));
    loader.installed_lookup_dependencies = loader
        .command_surface
        .iter()
        .map(|name| lookup(name))
        .collect();
    loader.lookup_dependencies = [
        "::namespace",
        "::info",
        "::set",
        "::list",
        "::proc",
        "::rename",
        "::return",
        "::error",
        "::catch",
        "::trace",
        "::oo::class",
        "::oo::object",
        "::oo::define",
        "::oo::objdefine",
    ]
    .into_iter()
    .map(lookup)
    .collect();
    // The provider's own objects, parser state and mutable metaclass all live
    // here. Opaque object mutation also withdraws the installation recipe.
    loader.state_dependency_namespaces = vec!["::itcl".to_owned()];
}

fn lookup(name: &str) -> TrustedCommandLookup {
    TrustedCommandLookup {
        head: name.to_owned(),
        namespace: "::itcl".to_owned(),
        registry_identity: name.to_owned(),
        required: true,
    }
}
