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

use std::sync::Arc;
use tcl_binding::command_binding::ModuleDefinitionScriptRetention;
use tcl_binding::declarations::{
    ClassDef, LogicalSourceClassDeclaration, LogicalSourceMemberDeclaration,
    LogicalSourceMemberInsertion, LogicalSourceRelationStatement, LogicalSourceSelfSelector,
    MethodDef,
};
use tcl_lexer::SourceImage;
use tcl_model::class_members::MemberSide;
use tcl_model::input::ResolvedAnalysisInput;

use super::AnalysisResult;

impl AnalysisResult {
    /// Original source factory/name/relation ownership does not require a CU
    /// or diagnostic execution. Structural LSP indexes borrow this same facet.
    pub(crate) fn retain_logical_class_source_factories(
        &mut self,
        registry: tcl_registry::facts::FactView<'_>,
    ) {
        let sources = self
            .logical_class_declarations
            .iter()
            .map(|declaration| {
                let class = self
                    .all_classes
                    .values()
                    .find(|class| declaration.matches(self, class))?;
                let factory = self.logical_class_factory(class, &declaration.image);
                let coordinate = factory
                    .as_ref()
                    .map(|factory| factory.source_slot().clone());
                let name_word = factory
                    .as_ref()
                    .and_then(|factory| factory.name_input().logical_input())
                    .map(|name| name.original_word().clone());
                let relations = factory
                    .as_ref()
                    .and_then(|factory| self.logical_relation_providers(class, factory, registry));
                Some((coordinate, name_word, relations))
            })
            .collect::<Vec<_>>();
        for (declaration, source) in self.logical_class_declarations.iter_mut().zip(sources) {
            if let Some((coordinate, name_word, relations)) = source {
                declaration.candidate_coordinate = coordinate;
                declaration.name_word = name_word;
                declaration.relations = relations;
            } else {
                declaration.candidate_coordinate = None;
                declaration.name_word = None;
                declaration.relations = None;
            }
        }
    }

    /// The distinct actual Module issuer still owns class-body syntax.
    pub(crate) fn retain_logical_class_body_sources(
        &mut self,
        module: &tcl_binding::command_binding::ir::Module,
        registry: tcl_registry::facts::FactView<'_>,
    ) {
        self.retain_logical_class_source_factories(registry);
        let bodies = self
            .logical_class_declarations
            .iter()
            .map(|declaration| {
                let class = self
                    .all_classes
                    .values()
                    .find(|class| declaration.matches(self, class))?;
                module
                    .original_class_definition_body_source(class, registry)
                    .filter(|source| {
                        source.matches_source_input(&declaration.image, &declaration.input)
                    })
                    .map(|source| source.body_word().clone())
            })
            .collect::<Vec<_>>();
        for (declaration, body) in self.logical_class_declarations.iter_mut().zip(bodies) {
            declaration.body_word = body;
        }
    }

    /// A current selected member and genuine whole name word supply insertion data.
    /// Computed/generated names without a static original operand remain unavailable.
    #[must_use]
    pub fn logical_source_member_insertion(
        &self,
        class: &ClassDef,
        side: MemberSide,
        method: &MethodDef,
    ) -> Option<LogicalSourceMemberInsertion> {
        let class_owner = self.logical_source_class_declaration(class)?;
        let members = match side {
            MemberSide::Instance => &class.methods,
            MemberSide::ClassObject => &class.class_methods,
        };
        members
            .values()
            .any(|current| std::ptr::eq(current, method))
            .then_some(())?;
        class_owner.member(side, method)?;
        let config = class_owner.input.lexer_config();
        let original = class
            .original_members
            .logical_name_operand(side, method, &class_owner.input, &class_owner.image)?
            .clone();
        let value = tcl_syntax::word_rules::original_static_word_unicode_value(&original)?;
        if value.contains(&0) || value.as_slice() != method.name.as_bytes() {
            return None;
        }
        let name = String::from_utf8(value).ok()?;
        let word = tcl_syntax::word_rules::lexical_unicode_source_word(&name, config)?;
        Some(LogicalSourceMemberInsertion { name, word })
    }

    /// Readonly owning-type advice for an original member declaration or a
    /// positioned lexical self selector. Source membership supplies no dispatch.
    #[must_use]
    pub fn logical_source_member_type_at(
        &self,
        image: &SourceImage,
        config: tcl_lexer::LexerConfig,
        cursor: u32,
    ) -> Option<&ClassDef> {
        let selected = self.logical_source_member_at(image, config, cursor)?;
        self.logical_source_member_class(&selected)
    }

    /// A selected original declaration or genuine self selector in the current
    /// Logical source. The receipt supplies no dispatch, lookup closure or edit.
    #[must_use]
    pub fn logical_source_member_at(
        &self,
        image: &SourceImage,
        config: tcl_lexer::LexerConfig,
        cursor: u32,
    ) -> Option<LogicalSourceMemberDeclaration> {
        let input = self.resolved_input.as_ref()?;
        if input.lexer_config() != config
            || !self.matches_original_source_image(image, config)
            || !self.allows_retained_logical_declaration_advice()
        {
            return None;
        }
        match self
            .logical_member_declarations_at(image, input, cursor)
            .as_slice()
        {
            [selected] => return Some(selected.clone()),
            [] => {}
            _ => return None,
        }
        self.logical_self_selector_at(image, config, cursor, input)
    }

    /// Original declaring member behind the actual retained source frame at
    /// this occurrence. Unrepresented bodies cannot infer a caller from spans.
    #[must_use]
    pub fn logical_source_member_frame_at(
        &self,
        image: &SourceImage,
        config: tcl_lexer::LexerConfig,
        cursor: u32,
    ) -> Option<LogicalSourceMemberDeclaration> {
        let input = self.resolved_input.as_ref()?;
        if input.lexer_config() != config
            || !self.matches_original_source_image(image, config)
            || !self.allows_retained_logical_declaration_advice()
        {
            return None;
        }
        let bindings = self.retained_command_realm()?.source_bindings_ref();
        let frame =
            tcl_binding::command_binding::SourceCommandBindings::logical_source_member_frame_at_offset(
                bindings, input, image, cursor, config,
            )?;
        if !matches!(
            frame.frame().layout(),
            tcl_names::variable::VariableExecutionFrame::ReceiverMethod { .. }
        ) {
            return None;
        }
        let mut selected = None;
        for class in self.all_classes.values() {
            let Some(owner) = self.logical_source_class_declaration(class) else {
                continue;
            };
            for (side, members) in [
                (MemberSide::Instance, &class.methods),
                (MemberSide::ClassObject, &class.class_methods),
            ] {
                for method in members.values() {
                    let matches = class
                        .original_members
                        .logical_body_operand(side, method, input, image)
                        .and_then(|body| body.content_span().ok())
                        .is_some_and(|content| {
                            content.start() == frame.source().base()
                                && image
                                    .try_text()
                                    .ok()
                                    .and_then(|source| source.get(content.as_range()))
                                    == frame.source().try_text().ok()
                        });
                    if matches {
                        let member = owner.member(side, method)?;
                        if selected.is_some() {
                            return None;
                        }
                        selected = Some(member);
                    }
                }
            }
        }
        selected
    }

    fn logical_member_declarations_at(
        &self,
        image: &SourceImage,
        input: &ResolvedAnalysisInput,
        cursor: u32,
    ) -> Vec<LogicalSourceMemberDeclaration> {
        let contains =
            |word: &tcl_lexer::NativeWord| word.span().as_range().contains(&(cursor as usize));
        let mut selected = Vec::new();
        for class in self.all_classes.values() {
            let Some(owner) = self.logical_source_class_declaration(class) else {
                continue;
            };
            for (side, members) in [
                (MemberSide::Instance, &class.methods),
                (MemberSide::ClassObject, &class.class_methods),
            ] {
                for method in members.values() {
                    let Some(name) = class
                        .original_members
                        .logical_name_operand(side, method, input, image)
                    else {
                        continue;
                    };
                    if let Some(member) = owner.member(side, method)
                        && contains(name)
                    {
                        selected.push(member);
                    }
                }
            }
        }
        selected
    }

    /// Retain the genuine Registry self-dispatch operand and original member
    /// catalogue body, independently of entered receiver-frame availability.
    #[must_use]
    pub fn logical_source_self_selector_at(
        &self,
        source: &str,
        cursor: u32,
    ) -> Option<LogicalSourceSelfSelector> {
        let image = SourceImage::document(source);
        let input = self.resolved_input.as_ref()?;
        let config = input.lexer_config();
        (self.allows_retained_logical_declaration_advice()
            && self.matches_original_source_image(&image, config))
        .then_some(())?;
        let realm = self.retained_command_realm()?;
        let registry = self.resolved_registry()?;
        let bindings = realm.source_bindings_ref();
        let mut selected = None;
        for invocation in &self.command_invocations {
            let Some(command) = bindings.original_logical_source_command_at_in_source(
                input,
                &image,
                invocation.range.start(),
                config,
            ) else {
                continue;
            };
            let Some(selector) = command.native_words().get(1).filter(|word| {
                !word.group().expand && word.span().start() <= cursor && cursor < word.span().end()
            }) else {
                continue;
            };
            tcl_syntax::word_rules::original_static_word_unicode_value(selector)?;
            let mut tokens = tcl_binding::command_binding::ir::CommandTokens::from_segmented(
                &image.source_map(),
                config,
                command.command(),
            );
            realm.stamp_original_tokens(&mut tokens);
            let context =
                tcl_binding::registry_invocation::InvocationMetadataContext::for_analysis_input(
                    registry, input,
                )?;
            let resolved =
                tcl_binding::registry_invocation::logical_structured_invocation_with_metadata_context(
                    registry,
                    context,
                    &tokens,
                    Some(bindings),
                )?;
            if registry.method_dispatch_keyword(resolved.canonical_command())
                != Some(tcl_registry::MethodDispatchKind::SelfDispatch)
                || resolved.written_argument(0) != Some(0)
            {
                return None;
            }
            let body = tcl_binding::registry_invocation::source_structure::source_registry_words_at(
                source, self, invocation.range.start(),
            ).and_then(|words| match words.source() {
                tcl_binding::registry_invocation::source_structure::OriginalRegistrySource::SourceTransitions(advice) =>
                    advice.original_definition_member_source_body().cloned(),
                _ => None,
            }).or_else(|| {
                tcl_binding::registry_invocation::source_structure::source_logical_absolute_command_candidate_at(
                    source, self, invocation.range.start(),
                ).and_then(|candidate| candidate.original_member_source_body().cloned())
            })?;
            let caller = self.logical_source_member_for_original_body(&body)?;
            if selected.is_some() {
                return None;
            }
            let relations = if caller.side() == MemberSide::Instance {
                self.logical_source_class_relation_candidates(
                    self.logical_source_member_class(&caller)?,
                )?
            } else {
                Vec::new()
            };
            selected = Some(LogicalSourceSelfSelector {
                relations,
                caller,
                command_start: invocation.range.start(),
                selector: selector.clone(),
            });
        }
        selected
    }

    fn logical_self_selector_at(
        &self,
        image: &SourceImage,
        config: tcl_lexer::LexerConfig,
        cursor: u32,
        input: &ResolvedAnalysisInput,
    ) -> Option<LogicalSourceMemberDeclaration> {
        (config == input.lexer_config() && self.resolved_input.as_ref() == Some(input))
            .then_some(())?;
        let request = self.logical_source_self_selector_at(image.try_text().ok()?, cursor)?;
        let class = self.logical_source_member_class(request.caller())?;
        let owner = self.logical_source_class_declaration(class)?;
        let selector = tcl_syntax::word_rules::original_static_word_unicode_value(
            request.original_selector(),
        )?;
        let members = match request.caller().side() {
            MemberSide::Instance => &class.methods,
            MemberSide::ClassObject => &class.class_methods,
        };
        let mut selected = None;
        for method in members.values() {
            let Some(name) = class.original_members.logical_name_operand(
                request.caller().side(),
                method,
                input,
                image,
            ) else {
                continue;
            };
            if tcl_syntax::word_rules::original_static_word_unicode_value(name).as_ref()
                != Some(&selector)
            {
                continue;
            }
            if selected.is_some() {
                return None;
            }
            selected = owner.member(request.caller().side(), method);
        }
        selected
    }

    fn logical_relation_providers(
        &self,
        class: &ClassDef,
        factory: &tcl_binding::command_binding::OriginalSourceClassDeclaration,
        registry: tcl_registry::facts::FactView<'_>,
    ) -> Option<Vec<tcl_binding::command_binding::LogicalSourceClassRelationProvider>> {
        let input = self.resolved_input.as_ref()?;
        let bindings = self.retained_command_realm()?.source_bindings_ref();
        let statements =
            self.logical_relation_statements(class, factory, |body, words, operand| {
                let provider = bindings
                    .logical_class_relation_provider(body, words, operand, input, registry)?;
                provider.matches_receiver(self, class).then_some(provider)
            })?;
        let mut supers = Vec::<tcl_core_types::ByteCommandSlot>::new();
        let mut mixins = Vec::<tcl_core_types::ByteCommandSlot>::new();
        let mut providers = Vec::new();
        for statement in statements {
            let current = match statement.relation {
                tcl_registry::definer::RelationSlot::Superclass => &mut supers,
                tcl_registry::definer::RelationSlot::Mixin => &mut mixins,
                tcl_registry::definer::RelationSlot::Filter => continue,
            };
            let slots = statement
                .operands
                .iter()
                .map(|provider| provider.source_slot().clone())
                .collect::<Vec<_>>();
            statement.apply_values(current, &slots);
            providers.extend(statement.operands);
        }
        supers.extend(mixins);
        let mut selected = Vec::new();
        for slot in supers {
            if let Some(provider) = providers
                .iter()
                .find(|provider| provider.source_slot() == &slot)
                && !selected.iter().any(
                    |selected: &&tcl_binding::command_binding::LogicalSourceClassRelationProvider| {
                        selected.source_slot() == &slot
                    },
                )
            {
                selected.push(provider);
            }
        }
        Some(selected.into_iter().cloned().collect())
    }

    fn logical_class_factory(
        &self,
        class: &ClassDef,
        image: &SourceImage,
    ) -> Option<tcl_binding::command_binding::OriginalSourceClassDeclaration> {
        let source = image.try_text().ok()?;
        self.command_invocations.iter().find_map(|invocation| {
            if invocation.range.start() >= class.body_span.start() {
                return None;
            }
            let factory =
                tcl_binding::registry_invocation::source_structure::source_class_declaration_at(
                    source,
                    self,
                    invocation.range.start(),
                )?;
            std::ptr::eq(factory.logical_source_class(self)?, class).then_some(())?;
            let original = factory.name_input().logical_input()?;
            (tcl_syntax::word_rules::original_static_word_unicode_value(original.original_word())
                .as_deref()
                == Some(original.bytes()))
            .then_some(())?;
            Some(factory)
        })
    }

    fn logical_relation_statements<T>(
        &self,
        class: &ClassDef,
        factory: &tcl_binding::command_binding::OriginalSourceClassDeclaration,
        resolve: impl Fn(
            &tcl_binding::registry_invocation::OriginalSourceScriptBody,
            &[tcl_lexer::NativeWord],
            &tcl_lexer::NativeWord,
        ) -> Option<T>,
    ) -> Option<Vec<LogicalSourceRelationStatement<T>>> {
        if class.member_set_incomplete
            || !class.original_members.logical_relation_coverage_available()
        {
            return None;
        }
        let input = self.resolved_input.as_ref()?;
        let context = input.context_registry();
        let source = self
            .retained_command_realm()?
            .original_source_image()?
            .try_text()
            .ok()?;
        let words = tcl_binding::registry_invocation::source_structure::source_registry_words_at(
            source,
            self,
            factory.factory().site().offset,
        )?;
        let body = words
            .source_script_bodies(&context)
            .into_iter()
            .find(|body| {
                body.original_container()
                    .tokens()
                    .first()
                    .is_some_and(|token| token.span == class.body_span)
            })?;
        let region = body.definition_member_region(&context, body.content_span())?;
        region.complete_original_commands()?;
        for words in region.original_commands() {
            region.checked_references(words)?;
        }
        let mut commands = class
            .original_members
            .logical_relation_commands()
            .iter()
            .collect::<Vec<_>>();
        commands.sort_by_key(|command| command.words.first().map(|word| word.span().start()));
        let mut statements = Vec::new();
        for command in commands {
            if command.input != *input {
                return None;
            }
            if command.relation == tcl_registry::definer::RelationSlot::Filter
                || command.side? != MemberSide::Instance
            {
                continue;
            }
            let mut operands = Vec::new();
            for reference in region.checked_references(&command.words)? {
                if reference.kind() != tcl_registry::definer::MemberRefKind::Class {
                    return None;
                }
                operands.push(resolve(&body, &command.words, reference.original_word())?);
            }
            statements.push(LogicalSourceRelationStatement {
                relation: command.relation,
                slot: command.slot?,
                operation: command.operation?,
                operands,
            });
        }
        Some(statements)
    }

    /// Complete original relation statements retain conditional external lookup
    /// candidates without supplying loaded classes or a native relation table.
    #[must_use]
    pub fn logical_source_class_relation_candidates(
        &self,
        class: &ClassDef,
    ) -> Option<
        Vec<
            LogicalSourceRelationStatement<
                tcl_binding::command_binding::LogicalSourceClassRelationCandidates,
            >,
        >,
    > {
        let owner = self.logical_source_class_declaration(class)?;
        let factory = self.logical_class_factory(class, &owner.image)?;
        let bindings = self.retained_command_realm()?.source_bindings_ref();
        let input = self.resolved_input.as_ref()?;
        let registry = self.resolved_registry()?;
        self.logical_relation_statements(class, &factory, |body, words, operand| {
            tcl_binding::command_binding::SourceCommandBindings::logical_class_relation_candidates(
                bindings, body, words, operand, input, registry,
            )
        })
    }

    /// Reborrow the actual current class behind a selected readonly member.
    #[must_use]
    pub fn logical_source_member_class(
        &self,
        member: &LogicalSourceMemberDeclaration,
    ) -> Option<&ClassDef> {
        let mut classes = self
            .all_classes
            .values()
            .filter(|class| member.class.matches(self, class));
        let class = classes.next()?;
        classes.next().is_none().then_some(class)
    }

    /// Join genuine callable body lineage to the retained complete member vector.
    /// This source caller purpose does not issue an entered receiver or dispatch.
    #[must_use]
    pub fn logical_source_member_for_original_body(
        &self,
        body: &tcl_binding::registry_invocation::OriginalSourceDefinitionMemberScriptBody,
    ) -> Option<LogicalSourceMemberDeclaration> {
        let input = self.resolved_input.as_ref()?;
        let realm = self.retained_command_realm()?;
        let origin = realm.source_bindings_ref().source_origin()?;
        let tcl_binding::registry_invocation::source_structure::OriginalRegistrySource::SourceTransitions(
            parent,
        ) = body.original_parent_body().source_words().source()
        else {
            return None;
        };
        Arc::ptr_eq(origin, &parent.site().source).then_some(())?;
        let image = body.original_container().image();
        if !body.matches_source(image, input.lexer_config())
            || !body.matches_context(input.borrowed_context_registry())
            || !self.matches_original_source_image(image, input.lexer_config())
        {
            return None;
        }
        let mut selected = None;
        for class in self.checked_logical_source_class_declarations()? {
            let owner = self.logical_source_class_declaration(class)?;
            for (side, methods) in [
                (MemberSide::Instance, &class.methods),
                (MemberSide::ClassObject, &class.class_methods),
            ] {
                for method in methods.values() {
                    if class
                        .original_members
                        .logical_member_body_corresponds(side, method, input, image, body)
                    {
                        if selected.is_some() {
                            return None;
                        }
                        selected = owner.member(side, method);
                    }
                }
            }
        }
        selected
    }

    /// Current typed Logical declaration selected by an actual naming or
    /// class-reference operand. Display labels supply no selection authority.
    #[must_use]
    pub fn logical_source_class_at(
        &self,
        image: &SourceImage,
        config: tcl_lexer::LexerConfig,
        cursor: u32,
    ) -> Option<&ClassDef> {
        let input = self.resolved_input.as_ref()?;
        if input.lexer_config() != config || !self.matches_original_source_image(image, config) {
            return None;
        }
        let contains =
            |word: &tcl_lexer::NativeWord| word.span().as_range().contains(&(cursor as usize));
        let mut selected = Vec::new();
        for class in self.all_classes.values() {
            let Some(owner) = self.logical_source_class_declaration(class) else {
                continue;
            };
            if owner.name_word.as_ref().is_some_and(contains) {
                selected.push(class);
            }
            if let Some(relations) = &owner.relations {
                for relation in relations {
                    if contains(relation.operand())
                        && relation.matches_receiver(self, class)
                        && let Some(
                            tcl_binding::command_binding::LogicalSourceClassRelationTarget::Source(
                                target,
                            ),
                        ) = relation.source_target(self)
                    {
                        selected.push(target);
                    }
                }
            }
        }
        if selected.is_empty() {
            let source = image.try_text().ok()?;
            for invocation in &self.command_invocations {
                let Some(call) =
                    tcl_binding::registry_invocation::source_structure::source_constructor_call_at(
                        source,
                        self,
                        invocation.range.start(),
                    )
                else {
                    continue;
                };
                if !call.original_words().first().is_some_and(contains) {
                    continue;
                }
                let class = call.class_declaration().logical_source_class(self)?;
                self.logical_source_class_declaration(class)?;
                selected.push(class);
            }
        }
        match selected.as_slice() {
            [class] => Some(*class),
            _ => None,
        }
    }

    /// Source-only direct edges selected by the actual parent-horizon graph.
    /// Unknown member/provider coverage is unavailable, never a known empty list.
    #[must_use]
    pub fn logical_source_direct_classes<'a>(
        &'a self,
        class: &ClassDef,
    ) -> Option<Vec<&'a ClassDef>> {
        let owner = self.logical_source_class_declaration(class)?;
        let mut selected: Vec<&'a ClassDef> = Vec::new();
        for provider in owner.relations.as_ref()? {
            if !provider.matches_receiver(self, class) {
                return None;
            }
            match provider.source_target(self)? {
                tcl_binding::command_binding::LogicalSourceClassRelationTarget::Source(target) => {
                    self.logical_source_class_declaration(target)?;
                    if !selected
                        .iter()
                        .any(|selected| std::ptr::eq(*selected, target))
                    {
                        selected.push(target);
                    }
                }
                tcl_binding::command_binding::LogicalSourceClassRelationTarget::Registry => {}
                tcl_binding::command_binding::LogicalSourceClassRelationTarget::External(_) => {
                    return None;
                }
            }
        }
        Some(selected)
    }

    /// Every retained completed Logical class snapshot must reborrow uniquely.
    /// This checks that transport only; dynamic/unrepresented classes remain
    /// outside its positive source catalogue, never a class-absence census.
    #[must_use]
    pub fn checked_logical_source_class_declarations(&self) -> Option<Vec<&ClassDef>> {
        self.allows_retained_logical_declaration_advice()
            .then_some(())?;
        let mut classes = Vec::new();
        for declaration in &self.logical_class_declarations {
            let mut current = self
                .all_classes
                .values()
                .filter(|class| declaration.matches(self, class));
            let class = current.next()?;
            current.next().is_none().then_some(())?;
            self.logical_source_class_declaration(class)?;
            classes.push(class);
        }
        (classes.len() == self.all_classes.len()).then_some(classes)
    }

    /// A current actual class must still agree with the completed source walk.
    /// Reporting qualified labels are excluded; altered member metadata declines.
    #[must_use]
    pub fn logical_source_class_declaration(
        &self,
        class: &ClassDef,
    ) -> Option<&LogicalSourceClassDeclaration> {
        self.all_classes
            .values()
            .chain(self.original_class_declarations().map(
                tcl_binding::signature_scan::original_name::SourceDeclarationMetadata::metadata,
            ))
            .chain(
                self.logical_class_declarations
                    .iter()
                    .map(LogicalSourceClassDeclaration::metadata),
            )
            .any(|current| std::ptr::eq(current, class))
            .then_some(())?;
        let mut declarations = self
            .logical_class_declarations
            .iter()
            .filter(|declaration| declaration.matches(self, class));
        let selected = declarations.next()?;
        declarations.next().is_none().then_some(selected)
    }
}
