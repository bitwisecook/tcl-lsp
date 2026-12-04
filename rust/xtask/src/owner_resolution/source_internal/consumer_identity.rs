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

//! The identity of a path, field, binding or expression in a consumer body.

use super::declarations::{
    accessible, declaration, flatten_use, item_name, pattern_bindings,
    source_attrs_preserve_routes, source_type_attrs_preserve_routes, supported_generics,
    supported_path_arguments,
};
use super::module_resolution::unsupported_binding;
use super::{
    ConsumerReferences, Declaration, DeclaredFieldIdentity, EXTERN_CALLER, TypedReference,
};
use std::collections::BTreeSet;
use syn::visit;
use syn::visit::Visit;

impl ConsumerReferences<'_> {
    pub(super) fn tracks_binding(&self, binding: &syn::PatIdent) -> bool {
        !self.foreign
            || (binding.by_ref.is_none()
                && binding.mutability.is_none()
                && super::super::route_attrs_are_plain(&binding.attrs))
    }

    pub(super) fn receiver_matches(&self, identity: &str, target: &str) -> bool {
        identity == target || (!self.foreign && Self::unwrapped_pointer(identity) == Some(target))
    }

    /// `Option::map(Owner::method)` applies the owner path to the same single
    /// value the closure form binds.
    pub(super) fn option_map_applies_target(&self, call: &syn::ExprMethodCall) -> bool {
        if call.method == "map"
            && call.turbofish.is_none()
            && super::super::route_attrs_are_plain(&call.attrs)
            && call.args.len() == 1
            && let Some(syn::Expr::Path(path)) = call.args.first()
            && path.qself.is_none()
            && super::super::route_attrs_are_plain(&path.attrs)
            && (!self.foreign || supported_path_arguments(&path.path))
            && path
                .path
                .segments
                .first()
                .is_none_or(|head| !self.shadowed.contains(&head.ident.to_string()))
            && self
                .modules
                .resolve(&self.row.consumer_module, &path.path, 0)
                .as_ref()
                == Some(&self.target)
            && let Some((target_type, _)) = self.target.rsplit_once("::")
            && let Some(value) = self.expression_identity(&call.receiver)
            && value
                .identity
                .strip_prefix("Option<")
                .and_then(|inner| inner.strip_suffix('>'))
                .is_some_and(|inner| self.receiver_matches(inner, target_type))
            && value.origin == self.row.route
        {
            return true;
        }
        false
    }

    fn type_is_shadowed(&self, ty: &syn::Type) -> bool {
        struct ShadowedType<'a> {
            names: &'a BTreeSet<String>,
            found: bool,
        }
        impl<'ast> Visit<'ast> for ShadowedType<'_> {
            fn visit_type_path(&mut self, ty: &'ast syn::TypePath) {
                if ty.path.leading_colon.is_none()
                    && ty
                        .path
                        .segments
                        .first()
                        .is_some_and(|segment| self.names.contains(&segment.ident.to_string()))
                {
                    self.found = true;
                }
                visit::visit_type_path(self, ty);
            }
        }
        let mut query = ShadowedType {
            names: &self.type_import_shadows,
            found: false,
        };
        query.visit_type(ty);
        query.found
    }

    fn parameter_origin_is_shadowed(&self, value: &TypedReference) -> bool {
        let name = value.origin.strip_prefix("parameter:").or_else(|| {
            value
                .origin
                .strip_prefix("parameter-field:")?
                .split_once(':')
                .map(|(name, _)| name)
        });
        let Some(name) = name else {
            return false;
        };
        let Some(signature) = self.consumer.signature else {
            return true;
        };
        let Some(parameter) = signature.inputs.iter().find_map(|argument| match argument {
            syn::FnArg::Typed(parameter) if matches!(parameter.pat.as_ref(), syn::Pat::Ident(binding) if binding.ident == name) => Some(parameter),
            _ => None,
        }) else { return true; };
        // A body import cannot donate a nominal type spelling to the bounded
        // parameter proof. Qualified declaration paths retain their own origin.
        self.type_is_shadowed(&parameter.ty)
    }

    pub(super) fn clear_pattern(&mut self, pattern: &syn::Pat) {
        let Some(names) = pattern_bindings(pattern) else {
            self.invalid = true;
            return;
        };
        for name in names {
            self.locals.remove(&name);
            self.shadowed.insert(name);
        }
    }

    fn standard_binding(item: &syn::Item, name: &str) -> bool {
        item_name(item).as_deref() == Some(name) || unsupported_binding(item, name)
    }

    fn standard_path(&self, module: &str, path: &syn::Path, expected: &str) -> bool {
        let Some((krate, module, _)) = self.modules.module_context(module) else {
            return false;
        };
        if path.leading_colon.is_some()
            || krate.modules.contains_key("crate::std")
            || path
                .segments
                .iter()
                .take(path.segments.len().saturating_sub(1))
                .any(|segment| !matches!(segment.arguments, syn::PathArguments::None))
        {
            return false;
        }
        let Some(file) = krate.modules.get(module).map(|module| &module.file) else {
            return false;
        };
        if [module, "crate"].into_iter().any(|scope| {
            krate.modules.get(scope).is_some_and(|module| module.file.items.iter().any(|item| {
                Self::standard_binding(item, "std")
                    || matches!(item, syn::Item::Use(import) if super::super::use_declares(&import.tree, "std"))
            }))
        }) {
            return false;
        }
        let written = path
            .segments
            .iter()
            .map(|segment| segment.ident.to_string())
            .collect::<Vec<_>>()
            .join("::");
        if written == expected {
            return true;
        }
        if path.segments.len() != 1 {
            return false;
        }
        let local = written.as_str();
        let mut imports = Vec::new();
        for item in &file.items {
            if Self::standard_binding(item, local) {
                return false;
            }
            if let syn::Item::Use(import) = item {
                let mut bindings = Vec::new();
                if flatten_use(&import.tree, &mut Vec::new(), &mut bindings).is_none() {
                    return false;
                }
                for (name, route) in bindings {
                    if name == local {
                        if !super::super::route_attrs_are_plain(&import.attrs) {
                            return false;
                        }
                        imports.push(route.join("::"));
                    }
                }
            }
        }
        if !imports.is_empty() {
            return imports.as_slice() == [expected];
        }
        matches!(
            expected,
            "std::option::Option"
                | "std::vec::Vec"
                | "std::boxed::Box"
                | "std::iter::Iterator"
                | "std::clone::Clone"
        ) && local == expected.rsplit("::").next().unwrap_or_default()
    }

    pub(super) fn unwrapped_pointer(identity: &str) -> Option<&str> {
        ["Arc<", "Rc<", "Box<"]
            .into_iter()
            .find_map(|prefix| identity.strip_prefix(prefix)?.strip_suffix('>'))
    }

    pub(super) fn bind_option_pattern(&mut self, pattern: &syn::Pat, value: TypedReference) {
        let syn::Pat::TupleStruct(pattern) = pattern else {
            return;
        };
        if !super::super::route_attrs_are_plain(&pattern.attrs)
            || pattern.elems.len() != 1
            || !pattern.path.is_ident("Some")
            || self.shadowed.contains("Some")
            || self.modules.modules.get(&self.row.consumer_module).is_none_or(|module| {
                module.file.items.iter().any(|item| {
                    Self::standard_binding(item, "Some")
                        || matches!(item, syn::Item::Use(import) if super::super::use_declares(&import.tree, "Some"))
                })
            })
        {
            return;
        }
        let syn::Pat::Ident(binding) = &pattern.elems[0] else {
            return;
        };
        if binding.subpat.is_some()
            || !self.tracks_binding(binding)
            || !super::super::route_attrs_are_plain(&binding.attrs)
        {
            return;
        }
        let Some(inner) = value
            .identity
            .strip_prefix("Option<")
            .and_then(|value| value.strip_suffix('>'))
        else {
            return;
        };
        self.locals.insert(
            binding.ident.to_string(),
            TypedReference {
                identity: inner.into(),
                origin: value.origin,
            },
        );
    }

    pub(super) fn bind_enum_pattern(&mut self, pattern: &syn::Pat, value: &TypedReference) {
        let syn::Pat::TupleStruct(pattern) = pattern else {
            return;
        };
        if !super::super::route_attrs_are_plain(&pattern.attrs) || pattern.elems.len() != 1 {
            return;
        }
        let syn::Pat::Ident(binding) = &pattern.elems[0] else {
            return;
        };
        if binding.subpat.is_some()
            || !self.tracks_binding(binding)
            || !super::super::route_attrs_are_plain(&binding.attrs)
        {
            return;
        }
        let identity = Self::unwrapped_pointer(&value.identity).unwrap_or(&value.identity);
        let Some((module, name)) = identity.rsplit_once("::") else {
            return;
        };
        let Some((krate, local, prefix)) = self.modules.module_context(module) else {
            return;
        };
        let Some(source) = krate.modules.get(local) else {
            return;
        };
        let caller = if prefix.is_some() {
            EXTERN_CALLER
        } else {
            &self.row.consumer_module
        };
        let mut enums = source.file.items.iter().filter_map(|item| match item {
            syn::Item::Enum(item) if item.ident == name => Some(item),
            _ => None,
        });
        let Some(item) = enums.next() else {
            return;
        };
        if enums.next().is_some()
            || !source_type_attrs_preserve_routes(&item.attrs)
            || !supported_generics(&item.generics)
            || !accessible(&item.vis, local, caller)
            || item.variants.iter().any(|variant| {
                !source_attrs_preserve_routes(&variant.attrs)
                    || variant.discriminant.is_some()
                    || variant
                        .fields
                        .iter()
                        .any(|field| !source_attrs_preserve_routes(&field.attrs))
            })
        {
            return;
        }
        let Some(variant_name) = pattern
            .path
            .segments
            .last()
            .map(|part| part.ident.to_string())
        else {
            return;
        };
        if !supported_path_arguments(&pattern.path)
            || self
                .modules
                .resolve(&self.row.consumer_module, &pattern.path, 0)
                .as_deref()
                != Some(format!("{identity}::{variant_name}").as_str())
        {
            return;
        }
        let mut variants = item
            .variants
            .iter()
            .filter(|variant| variant.ident == variant_name);
        let Some(variant) = variants.next() else {
            return;
        };
        if variants.next().is_some() {
            return;
        }
        let syn::Fields::Unnamed(fields) = &variant.fields else {
            return;
        };
        if fields.unnamed.len() != 1 {
            return;
        }
        let Some(field_identity) = self.type_identity_in(module, &fields.unnamed[0].ty, None)
        else {
            return;
        };
        self.locals.insert(
            binding.ident.to_string(),
            TypedReference {
                identity: field_identity,
                origin: format!("{}:variant:{variant_name}:0", value.origin),
            },
        );
    }

    fn type_identity_in(
        &self,
        module: &str,
        ty: &syn::Type,
        self_type: Option<&syn::Path>,
    ) -> Option<String> {
        match ty {
            syn::Type::Reference(ty) if !self.foreign || ty.mutability.is_none() => {
                self.type_identity_in(module, &ty.elem, self_type)
            }
            syn::Type::ImplTrait(ty) => {
                let mut item = None;
                for bound in &ty.bounds {
                    let syn::TypeParamBound::Trait(bound) = bound else {
                        return None;
                    };
                    if bound.lifetimes.is_some()
                        || bound.maybe.is_some()
                        || bound.modifiers.require_empty().is_err()
                    {
                        return None;
                    }
                    if self.standard_path(module, &bound.path, "std::clone::Clone")
                        && matches!(
                            bound.path.segments.last()?.arguments,
                            syn::PathArguments::None
                        )
                    {
                        continue;
                    }
                    if !self.standard_path(module, &bound.path, "std::iter::Iterator")
                        || item.is_some()
                    {
                        return None;
                    }
                    let syn::PathArguments::AngleBracketed(arguments) =
                        &bound.path.segments.last()?.arguments
                    else {
                        return None;
                    };
                    let arguments = arguments.args.iter().collect::<Vec<_>>();
                    let [syn::GenericArgument::AssocType(binding)] = arguments.as_slice() else {
                        return None;
                    };
                    if binding.ident != "Item" || binding.generics.is_some() {
                        return None;
                    }
                    item = Some(self.type_identity_in(module, &binding.ty, self_type)?);
                }
                Some(format!("Iter<{}>", item?))
            }
            syn::Type::Path(ty) if ty.qself.is_none() => {
                if ty.path.is_ident("Self") {
                    return self.resolve_type_path(module, self_type?);
                }
                let last = ty.path.segments.last()?;
                if let Some((wrapper, _expected)) = [
                    ("Option", "std::option::Option"),
                    ("Vec", "std::vec::Vec"),
                    ("Arc", "std::sync::Arc"),
                    ("Rc", "std::rc::Rc"),
                    ("Box", "std::boxed::Box"),
                ]
                .into_iter()
                .find(|(_, expected)| self.standard_path(module, &ty.path, expected))
                {
                    let syn::PathArguments::AngleBracketed(arguments) = &last.arguments else {
                        return None;
                    };
                    let arguments = arguments.args.iter().collect::<Vec<_>>();
                    let [syn::GenericArgument::Type(inner)] = arguments.as_slice() else {
                        return None;
                    };
                    return Some(format!(
                        "{wrapper}<{}>",
                        self.type_identity_in(module, inner, self_type)?
                    ));
                }
                supported_path_arguments(&ty.path).then_some(())?;
                self.resolve_type_path(module, &ty.path)
            }
            _ => None,
        }
    }

    pub(super) fn type_identity(&self, ty: &syn::Type) -> Option<String> {
        if self.foreign && self.type_is_shadowed(ty) {
            return None;
        }
        self.type_identity_in(&self.row.consumer_module, ty, self.consumer.owner_type)
    }

    fn resolve_type_path(&self, module: &str, path: &syn::Path) -> Option<String> {
        let (krate, local, prefix) = self.modules.module_context(module)?;
        let identity = krate.resolve(local, path, 0)?;
        Some(match prefix {
            Some(name) => format!("{name}::{identity}"),
            None => identity,
        })
    }

    fn declared_result(&self, module: &str, declaration: &Declaration<'_>) -> Option<String> {
        let syn::ReturnType::Type(_, result) = &declaration.signature?.output else {
            return None;
        };
        self.type_identity_in(module, result, declaration.owner_type)
    }

    fn function_result(&self, module: &str, entry: &str) -> Option<String> {
        let declaration = declaration(&self.modules.modules.get(module)?.file, entry)?;
        if self.foreign
            && (declaration.trait_impl
                || !accessible(declaration.visibility, module, &self.row.consumer_module))
        {
            return None;
        }
        self.declared_result(module, &declaration)
    }

    fn producer_result(&self, target: &str) -> Option<String> {
        let (prefix, identity) = target.split_once("::")?;
        if prefix == "crate" {
            let (index, _) = target
                .rmatch_indices("::")
                .find(|(index, _)| self.modules.modules.contains_key(&target[..*index]))?;
            return self.function_result(&target[..index], &target[index + 2..]);
        }
        let krate = self.modules.externs.get(prefix)?;
        let (module, entry) = identity.rsplit_once("::")?;
        if let Some(source) = krate.modules.get(module) {
            let declaration = declaration(&source.file, entry)?;
            if !accessible(declaration.visibility, module, EXTERN_CALLER) {
                return None;
            }
            return self.declared_result(&format!("{prefix}::{module}"), &declaration);
        }
        let (module, declaration) = krate.foreign_method(identity)?;
        self.declared_result(&format!("{prefix}::{module}"), &declaration)
    }

    fn declared_field_identity(
        &self,
        identity: &str,
        field: &syn::Ident,
    ) -> Option<DeclaredFieldIdentity> {
        let identity = Self::unwrapped_pointer(identity).unwrap_or(identity);
        let (module, owner) = identity.rsplit_once("::")?;
        let (krate, local, prefix) = self.modules.module_context(module)?;
        let file = &krate.modules.get(local)?.file;
        let caller = if prefix.is_some() {
            EXTERN_CALLER
        } else {
            &self.row.consumer_module
        };
        let mut structures = file.items.iter().filter_map(|item| match item {
            syn::Item::Struct(item) if item.ident == owner => Some(item),
            _ => None,
        });
        let structure = structures.next()?;
        if structures.next().is_some()
            || !source_type_attrs_preserve_routes(&structure.attrs)
            || !supported_generics(&structure.generics)
            || (prefix.is_some() && !accessible(&structure.vis, local, caller))
        {
            return None;
        }
        let mut fields = structure
            .fields
            .iter()
            .filter(|item| item.ident.as_ref() == Some(field));
        let Some(selected) = fields.next() else {
            return Some(DeclaredFieldIdentity::Missing);
        };
        if fields.next().is_some()
            || !super::super::route_attrs_are_plain(&selected.attrs)
            || !accessible(&selected.vis, local, caller)
        {
            return None;
        }
        Some(DeclaredFieldIdentity::Present(self.type_identity_in(
            module,
            &selected.ty,
            None,
        )?))
    }

    fn transparent_method_field<'a>(
        &self,
        module: &str,
        method: &'a syn::ImplItemFn,
        mutable: bool,
        target: &str,
    ) -> Option<&'a syn::Ident> {
        let signature = &method.sig;
        if signature.ident != if mutable { "deref_mut" } else { "deref" }
            || !source_attrs_preserve_routes(&method.attrs)
            || method.modifiers.require_empty().is_err()
            || !matches!(method.vis, syn::Visibility::Inherited)
            || signature.constness.is_some()
            || signature.asyncness.is_some()
            || !matches!(signature.safety, syn::Safety::Default)
            || signature.abi.is_some()
            || signature.variadic.is_some()
            || !signature.generics.params.is_empty()
            || signature.generics.where_clause.is_some()
            || signature.inputs.len() != 1
        {
            return None;
        }
        let receiver = signature.receiver()?;
        let syn::ReceiverKind::Reference(_, None, receiver_mutability) = &receiver.kind else {
            return None;
        };
        if !super::super::route_attrs_are_plain(&receiver.attrs)
            || receiver.mutability.is_some()
            || receiver_mutability.is_some() != mutable
        {
            return None;
        }
        let syn::ReturnType::Type(_, result) = &signature.output else {
            return None;
        };
        let syn::Type::Reference(result) = result.as_ref() else {
            return None;
        };
        if result.mutability.is_some() != mutable || result.lifetime.is_some() {
            return None;
        }
        let target_projection = matches!(result.elem.as_ref(), syn::Type::Path(path)
            if path.qself.is_none() && path.path.leading_colon.is_none()
            && path.path.segments.len() == 2
            && path.path.segments[0].ident == "Self" && path.path.segments[1].ident == "Target"
            && path.path.segments.iter().all(|segment| matches!(segment.arguments, syn::PathArguments::None)));
        if !target_projection
            && self.type_identity_in(module, &result.elem, None).as_deref() != Some(target)
        {
            return None;
        }
        let [syn::Stmt::Expr(syn::Expr::Reference(reference), None)] =
            method.block.stmts.as_slice()
        else {
            return None;
        };
        if !super::super::route_attrs_are_plain(&reference.attrs)
            || reference.mutability.is_some() != mutable
        {
            return None;
        }
        let syn::Expr::Field(field) = reference.expr.as_ref() else {
            return None;
        };
        if !super::super::route_attrs_are_plain(&field.attrs)
            || !matches!(field.base.as_ref(), syn::Expr::Path(path) if path.qself.is_none() && path.attrs.is_empty() && path.path.is_ident("self"))
        {
            return None;
        }
        let syn::Member::Named(field) = &field.member else {
            return None;
        };
        Some(field)
    }

    fn transparent_state_target(&self, identity: &str) -> Option<String> {
        let (module, _) = identity.rsplit_once("::")?;
        let file = &self.modules.modules.get(module)?.file;
        let mut dereferences = Vec::new();
        let mut mutable_dereferences = Vec::new();
        for item in &file.items {
            let syn::Item::Impl(implementation) = item else {
                continue;
            };
            let Some((trait_path, _)) = &implementation.trait_ else {
                continue;
            };
            if self
                .type_identity_in(module, &implementation.self_ty, None)
                .as_deref()
                != Some(identity)
            {
                continue;
            }
            let destination = if self.standard_path(module, trait_path, "std::ops::Deref") {
                &mut dereferences
            } else if self.standard_path(module, trait_path, "std::ops::DerefMut") {
                &mut mutable_dereferences
            } else {
                continue;
            };
            if !source_attrs_preserve_routes(&implementation.attrs)
                || implementation.modifiers.require_empty().is_err()
                || implementation.unsafety.is_some()
                || !implementation.generics.params.is_empty()
                || implementation.generics.where_clause.is_some()
            {
                return None;
            }
            destination.push(implementation);
        }
        let [immutable] = dereferences.as_slice() else {
            return None;
        };
        let [mutable] = mutable_dereferences.as_slice() else {
            return None;
        };
        if immutable.items.len() != 2 || mutable.items.len() != 1 {
            return None;
        }
        let mut target = None;
        let mut immutable_method = None;
        for item in &immutable.items {
            match item {
                syn::ImplItem::Type(item)
                    if item.ident == "Target"
                        && super::super::route_attrs_are_plain(&item.attrs)
                        && item.modifiers.require_empty().is_ok()
                        && matches!(item.vis, syn::Visibility::Inherited)
                        && item.generics.params.is_empty()
                        && item.generics.where_clause.is_none() =>
                {
                    if target.is_some() {
                        return None;
                    }
                    target = Some(self.type_identity_in(module, &item.ty, None)?);
                }
                syn::ImplItem::Fn(method) if immutable_method.is_none() => {
                    immutable_method = Some(method);
                }
                _ => return None,
            }
        }
        let target = target?;
        let [syn::ImplItem::Fn(mutable_method)] = mutable.items.as_slice() else {
            return None;
        };
        let mut selected_field = None;
        for (method, mutable) in [(immutable_method?, false), (mutable_method, true)] {
            let field = self.transparent_method_field(module, method, mutable, &target)?;
            if selected_field
                .as_ref()
                .is_some_and(|selected| selected != field)
            {
                return None;
            }
            selected_field = Some(field.clone());
        }
        let DeclaredFieldIdentity::Present(field_type) =
            self.declared_field_identity(identity, &selected_field?)?
        else {
            return None;
        };
        (field_type == format!("Box<{target}>")).then_some(target)
    }

    pub(super) fn field(
        &self,
        value: &TypedReference,
        field: &syn::Member,
    ) -> Option<TypedReference> {
        let syn::Member::Named(field) = field else {
            return None;
        };
        if let Some(identity) = self.binding_facts_slot(&value.identity, field) {
            // The facts slot is the binding record itself, so it adds no hop.
            return Some(TypedReference {
                identity,
                origin: value.origin.clone(),
            });
        }
        let identity = match self.declared_field_identity(&value.identity, field)? {
            DeclaredFieldIdentity::Present(identity) => identity,
            DeclaredFieldIdentity::Missing if value.origin == "self" => {
                let target = self.transparent_state_target(&value.identity)?;
                let DeclaredFieldIdentity::Present(identity) =
                    self.declared_field_identity(&target, field)?
                else {
                    return None;
                };
                identity
            }
            DeclaredFieldIdentity::Missing => return None,
        };
        let origin = if value.origin == "self" {
            format!("field:self.{field}")
        } else if let Some(fields) = value.origin.strip_prefix("field:self.") {
            if fields.split('.').count() >= 2 {
                return None;
            }
            format!("field:self.{fields}.{field}")
        } else if let Some(parameter) = value.origin.strip_prefix("parameter:") {
            format!("parameter-field:{parameter}:{field}")
        } else if let Some(previous) = value.origin.strip_prefix("parameter-field:") {
            let (parameter, fields) = previous.split_once(':')?;
            if fields.split('.').count() >= 2 {
                return None;
            }
            format!("parameter-field:{parameter}:{fields}.{field}")
        } else if let Some(producer) = value.origin.strip_prefix("self-producer:") {
            format!("producer-field:{producer}:{field}")
        } else {
            let producer = value.origin.strip_prefix("producer:")?;
            format!("producer-field:{producer}:{field}")
        };
        Some(TypedReference { identity, origin })
    }

    fn method_expression_identity(&self, call: &syn::ExprMethodCall) -> Option<TypedReference> {
        let mut value = self.expression_identity(&call.receiver)?;
        let name = call.method.to_string();
        if matches!(name.as_str(), "as_ref" | "as_mut")
            && call.args.is_empty()
            && call.turbofish.is_none()
            && value.identity.starts_with("Option<")
        {
            return Some(value);
        }
        if name == "as_deref" && call.args.is_empty() {
            let inner = value.identity.strip_prefix("Option<")?.strip_suffix('>')?;
            value.identity = format!("Option<{}>", Self::unwrapped_pointer(inner)?);
            return Some(value);
        }
        if name == "as_ref" && call.args.is_empty() {
            value.identity = Self::unwrapped_pointer(&value.identity)?.into();
            return Some(value);
        }
        if name == "iter" && call.args.is_empty() {
            value.identity = format!(
                "Iter<{}>",
                value.identity.strip_prefix("Vec<")?.strip_suffix('>')?
            );
            return Some(value);
        }
        if name == "skip" && call.args.len() == 1 && value.identity.starts_with("Iter<") {
            return Some(value);
        }
        if name == "zip" && call.args.len() == 1 && value.identity.starts_with("Iter<") {
            value.identity = format!(
                "Zip<{}>",
                value.identity.strip_prefix("Iter<")?.strip_suffix('>')?
            );
            return Some(value);
        }
        if call.args.is_empty()
            && call.turbofish.is_none()
            && let Some(projected) = self.binding_accessor(&value, &name)
        {
            return Some(projected);
        }
        if value.origin == "self" {
            let (module, owner) = value.identity.rsplit_once("::")?;
            let entry = format!("{owner}::{name}");
            return Some(TypedReference {
                identity: self.function_result(module, &entry)?,
                origin: format!("self-producer:{entry}"),
            });
        }
        None
    }

    pub(super) fn expression_identity(&self, expression: &syn::Expr) -> Option<TypedReference> {
        match expression {
            syn::Expr::Path(path) if path.path.is_ident("self") => Some(TypedReference {
                identity: self
                    .consumer
                    .owner_type
                    .and_then(|ty| self.modules.resolve(&self.row.consumer_module, ty, 0))?,
                origin: "self".into(),
            }),
            syn::Expr::Path(path) => {
                if path.qself.is_some() || !super::super::route_attrs_are_plain(&path.attrs) {
                    return None;
                }
                let value = self.locals.get(&path.path.get_ident()?.to_string())?;
                (!self.parameter_origin_is_shadowed(value)).then(|| value.clone())
            }
            syn::Expr::Reference(expression)
                if !self.foreign || expression.mutability.is_none() =>
            {
                self.expression_identity(&expression.expr)
            }
            syn::Expr::Paren(expression) => self.expression_identity(&expression.expr),
            syn::Expr::Try(expression) => {
                let mut value = self.expression_identity(&expression.expr)?;
                value.identity = value
                    .identity
                    .strip_prefix("Option<")?
                    .strip_suffix('>')?
                    .into();
                Some(value)
            }
            syn::Expr::Field(field) => {
                self.field(&self.expression_identity(&field.base)?, &field.member)
            }
            syn::Expr::Call(call) => {
                let syn::Expr::Path(path) = call.func.as_ref() else {
                    return None;
                };
                if path.qself.is_some()
                    || !super::super::route_attrs_are_plain(&call.attrs)
                    || !super::super::route_attrs_are_plain(&path.attrs)
                    || path
                        .path
                        .segments
                        .first()
                        .is_some_and(|part| self.shadowed.contains(&part.ident.to_string()))
                {
                    return None;
                }
                let target = self
                    .modules
                    .resolve(&self.row.consumer_module, &path.path, 0)?;
                if !target.starts_with("crate::") && !supported_path_arguments(&path.path) {
                    return None;
                }
                Some(TypedReference {
                    identity: self.producer_result(&target)?,
                    origin: format!("producer:{target}"),
                })
            }
            syn::Expr::MethodCall(call) => self.method_expression_identity(call),
            _ => None,
        }
    }

    /// A binding alias: `type Name = dependency::Type<Receipts>;`, a plain
    /// alias of another crate's generic IR type at this crate's receipts.
    /// Returns the dependency's struct identity and the receipts identity.
    fn binding_alias(&self, identity: &str) -> Option<(String, String)> {
        let identity = Self::unwrapped_pointer(identity).unwrap_or(identity);
        let (module, owner) = identity.rsplit_once("::")?;
        let file = &self.modules.modules.get(module)?.file;
        let mut aliases = file.items.iter().filter_map(|item| match item {
            syn::Item::Type(item) if item.ident == owner => Some(item),
            _ => None,
        });
        let alias = aliases.next()?;
        if aliases.next().is_some()
            || file.items.iter().any(|item| {
                matches!(item, syn::Item::Struct(item) if item.ident == owner)
                    || matches!(item, syn::Item::Enum(item) if item.ident == owner)
            })
            || !source_type_attrs_preserve_routes(&alias.attrs)
            || !alias.generics.params.is_empty()
            || !accessible(&alias.vis, module, &self.row.consumer_module)
        {
            return None;
        }
        let syn::Type::Path(ty) = alias.ty.as_ref() else {
            return None;
        };
        let segments = ty.path.segments.iter().collect::<Vec<_>>();
        let (last, prefix) = segments.split_last()?;
        if ty.qself.is_some()
            || ty.path.leading_colon.is_some()
            || !self
                .modules
                .externs
                .contains_key(&prefix.first()?.ident.to_string())
            || prefix
                .iter()
                .any(|segment| !matches!(segment.arguments, syn::PathArguments::None))
        {
            return None;
        }
        let syn::PathArguments::AngleBracketed(arguments) = &last.arguments else {
            return None;
        };
        let arguments = arguments.args.iter().collect::<Vec<_>>();
        let [syn::GenericArgument::Type(syn::Type::Path(receipts))] = arguments.as_slice() else {
            return None;
        };
        if receipts.qself.is_some() || !supported_path_arguments(&receipts.path) {
            return None;
        }
        let receipts = self.modules.resolve(module, &receipts.path, 0)?;
        let mut bare = ty.path.clone();
        bare.segments.last_mut()?.arguments = syn::PathArguments::None;
        Some((self.modules.resolve(module, &bare, 0)?, receipts))
    }

    /// The type of a binding alias's facts slot `field`: a `pub` field of the
    /// dependency's struct typed `F::Slot` for its single bounded parameter
    /// `F: Trait`, resolved through this crate's unique `impl Trait for
    /// Receipts { type Slot = T; }`.
    fn binding_facts_slot(&self, identity: &str, field: &syn::Ident) -> Option<String> {
        let (structure, receipts) = self.binding_alias(identity)?;
        let (dependency, inner) = structure.split_once("::")?;
        let externs = &self.modules.externs.get(dependency)?;
        let (inner_module, name) = inner.rsplit_once("::")?;
        let file = &externs.modules.get(inner_module)?.file;
        let mut structures = file.items.iter().filter_map(|item| match item {
            syn::Item::Struct(item) if item.ident == name => Some(item),
            _ => None,
        });
        let declared = structures.next()?;
        if structures.next().is_some() || declared.generics.where_clause.is_some() {
            return None;
        }
        let parameters = declared.generics.params.iter().collect::<Vec<_>>();
        let [syn::GenericParam::Type(parameter)] = parameters.as_slice() else {
            return None;
        };
        let bounds = parameter.bounds.iter().collect::<Vec<_>>();
        let [syn::TypeParamBound::Trait(bound)] = bounds.as_slice() else {
            return None;
        };
        if bound.lifetimes.is_some()
            || bound.modifiers.require_empty().is_err()
            || parameter.default.is_some()
            || !supported_path_arguments(&bound.path)
        {
            return None;
        }
        // Trait paths do not resolve as items, so the facts trait is named by
        // its dependency and its declared name.
        let facts_trait = (dependency, &bound.path.segments.last()?.ident);
        let mut fields = declared
            .fields
            .iter()
            .filter(|item| item.ident.as_ref() == Some(field));
        let selected = fields.next()?;
        if fields.next().is_some()
            || !matches!(selected.vis, syn::Visibility::Public(_))
            || !super::super::route_attrs_are_plain(&selected.attrs)
        {
            return None;
        }
        let syn::Type::Path(slot_type) = &selected.ty else {
            return None;
        };
        if slot_type.qself.is_some() || slot_type.path.leading_colon.is_some() {
            return None;
        }
        let [owner, slot] = slot_type.path.segments.iter().collect::<Vec<_>>()[..] else {
            return None;
        };
        if !matches!(owner.arguments, syn::PathArguments::None)
            || !matches!(slot.arguments, syn::PathArguments::None)
            || owner.ident != parameter.ident
        {
            return None;
        }
        self.receipts_slot(&receipts, facts_trait, &slot.ident)
    }

    /// `T` from this crate's unique `impl dependency::FactsTrait for Receipts
    /// { type Slot = T; }`.
    fn receipts_slot(
        &self,
        receipts: &str,
        (dependency, facts_trait): (&str, &syn::Ident),
        slot: &syn::Ident,
    ) -> Option<String> {
        let mut found = None;
        for (module, source) in &self.modules.modules {
            for item in &source.file.items {
                let syn::Item::Impl(implementation) = item else {
                    continue;
                };
                let Some((path, _)) = &implementation.trait_ else {
                    continue;
                };
                if path.leading_colon.is_some()
                    || !supported_path_arguments(path)
                    || path
                        .segments
                        .first()
                        .is_none_or(|first| first.ident != dependency)
                    || path
                        .segments
                        .last()
                        .is_none_or(|last| last.ident != *facts_trait)
                    || self
                        .type_identity_in(module, &implementation.self_ty, None)
                        .as_deref()
                        != Some(receipts)
                {
                    continue;
                }
                if found.is_some()
                    || !source_attrs_preserve_routes(&implementation.attrs)
                    || implementation.modifiers.require_empty().is_err()
                    || !implementation.generics.params.is_empty()
                {
                    return None;
                }
                let mut slots = implementation.items.iter().filter_map(|item| match item {
                    syn::ImplItem::Type(item) if item.ident == *slot => Some(item),
                    _ => None,
                });
                let declared = slots.next()?;
                if slots.next().is_some() || !declared.generics.params.is_empty() {
                    return None;
                }
                found = Some(self.type_identity_in(module, &declared.ty, None)?);
            }
        }
        found
    }

    /// A zero-argument extension-trait accessor on a binding alias whose body
    /// is only a projection of the receiver's fields (`&self.facts.entry`,
    /// `self.facts.binding.as_ref()`) carries the route of those fields.
    fn binding_accessor(&self, value: &TypedReference, name: &str) -> Option<TypedReference> {
        self.binding_alias(&value.identity)?;
        let identity = Self::unwrapped_pointer(&value.identity).unwrap_or(&value.identity);
        let mut found = None;
        for (module, source) in &self.modules.modules {
            for item in &source.file.items {
                let syn::Item::Impl(implementation) = item else {
                    continue;
                };
                if implementation.trait_.is_none()
                    || !implementation.generics.params.is_empty()
                    || self
                        .type_identity_in(module, &implementation.self_ty, None)
                        .as_deref()
                        != Some(identity)
                {
                    continue;
                }
                for item in &implementation.items {
                    let syn::ImplItem::Fn(method) = item else {
                        continue;
                    };
                    if method.sig.ident != name {
                        continue;
                    }
                    if found.is_some() {
                        return None;
                    }
                    found = Some(self.accessor_projection(module, method, value)?);
                }
            }
        }
        found
    }

    fn accessor_projection(
        &self,
        module: &str,
        method: &syn::ImplItemFn,
        value: &TypedReference,
    ) -> Option<TypedReference> {
        let signature = &method.sig;
        let receiver = signature.receiver()?;
        if !source_attrs_preserve_routes(&method.attrs)
            || !signature.generics.params.is_empty()
            || signature.generics.where_clause.is_some()
            || signature.inputs.len() != 1
            || receiver.mutability.is_some()
            || !matches!(&receiver.kind, syn::ReceiverKind::Reference(_, None, None))
        {
            return None;
        }
        let syn::ReturnType::Type(_, result) = &signature.output else {
            return None;
        };
        let [syn::Stmt::Expr(body, None)] = method.block.stmts.as_slice() else {
            return None;
        };
        let projected = self.projection(body, value)?;
        (self.type_identity_in(module, result, None)? == projected.identity).then_some(projected)
    }

    fn projection(&self, expression: &syn::Expr, value: &TypedReference) -> Option<TypedReference> {
        match expression {
            syn::Expr::Path(path)
                if path.qself.is_none()
                    && super::super::route_attrs_are_plain(&path.attrs)
                    && path.path.is_ident("self") =>
            {
                Some(value.clone())
            }
            syn::Expr::Reference(reference) if reference.mutability.is_none() => {
                self.projection(&reference.expr, value)
            }
            syn::Expr::Field(field) if super::super::route_attrs_are_plain(&field.attrs) => {
                self.field(&self.projection(&field.base, value)?, &field.member)
            }
            syn::Expr::MethodCall(call) if call.args.is_empty() && call.turbofish.is_none() => {
                let mut projected = self.projection(&call.receiver, value)?;
                let inner = projected
                    .identity
                    .strip_prefix("Option<")?
                    .strip_suffix('>')?;
                if call.method == "as_deref" {
                    projected.identity = format!("Option<{}>", Self::unwrapped_pointer(inner)?);
                } else if call.method != "as_ref" {
                    return None;
                }
                Some(projected)
            }
            _ => None,
        }
    }
}
