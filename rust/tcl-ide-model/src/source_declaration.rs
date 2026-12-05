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

//! Source identity retained for editor declaration advice.

use tcl_binding::declarations::{ClassDef, ProcDef};
use tcl_binding::declarations::{
    OriginalSourceMethodMetadata, OriginalSourcePropertyMetadata,
    OriginalSourceSpecialMemberMetadata,
};
use tcl_binding::signature_scan::original_name::SourceDeclarationMetadata;
use tcl_binding::signature_scan::scope::SignatureSourceNameInput;
use tcl_diagnostics::analyser::AnalysisResult;
use tcl_lexer::{LexerConfig, SourceImage, Span};
use tcl_model::class_members::MemberSide;
use tcl_names::command::CommandAllocationSite;

/// The readonly declaration purpose, without a runtime member-table identity.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OriginalDeclarationRole {
    /// The complete document command stream.
    Document,
    /// One independently retained procedure declaration.
    Procedure,
    /// One independently retained class declaration.
    Class,
    /// One member declaration in its independently selected receiver table.
    Method(MemberSide),
    /// One property declaration in its independently selected receiver table.
    Property(MemberSide),
    /// Nameless lifecycle syntax, without an invented method-name input.
    Special(
        MemberSide,
        tcl_registry::definer::DefinitionSpecialMemberKind,
    ),
}

/// Document-owned readonly declaration metadata. Complete source and scanner
/// equality remain authoritative even if a cached source digest collides.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OriginalDeclarationIdentity {
    uri: String,
    image: SourceImage,
    config: LexerConfig,
    role: OriginalDeclarationRole,
    site: Option<CommandAllocationSite>,
    owner: Option<CommandAllocationSite>,
    object_owner: Option<tcl_binding::command_binding::OriginalSourceObjectConfigurationTarget>,
    input: Option<SignatureSourceNameInput>,
    span: Span,
}

impl OriginalDeclarationIdentity {
    /// Retain the image and lexer configuration of this exact document.
    #[must_use]
    pub fn current_source(
        source: &str,
        analysis: &AnalysisResult,
    ) -> Option<(SourceImage, LexerConfig)> {
        let image = analysis.retained_command_realm()?.original_source_image()?;
        if image.channel() != tcl_lexer::SourceChannel::Document
            || image.bytes() != source.as_bytes()
        {
            return None;
        }
        let image = image.clone();
        let config = analysis.body_lexer_config?;
        analysis
            .matches_original_source_image(&image, config)
            .then_some((image, config))
    }
    /// Issue a readonly identity for the actual current document stream.
    #[must_use]
    pub fn for_document(uri: &str, source: &str, analysis: &AnalysisResult) -> Option<Self> {
        let (image, config) = Self::current_source(source, analysis)?;
        Some(Self {
            uri: uri.to_owned(),
            image,
            config,
            role: OriginalDeclarationRole::Document,
            site: None,
            owner: None,
            object_owner: None,
            input: None,
            span: Span::new(0, 0),
        })
    }
    /// Issue a class identity only for a member of this current original inventory.
    #[must_use]
    pub fn for_class(
        uri: &str,
        source: &str,
        analysis: &AnalysisResult,
        declaration: &SourceDeclarationMetadata<ClassDef>,
    ) -> Option<Self> {
        let (image, config) = Self::current_source(source, analysis)?;
        if !analysis
            .original_class_declarations()
            .any(|row| row == declaration)
            || declaration.name_input().source_image() != &image
            || declaration.name_input().lexer_config() != config
        {
            return None;
        }
        Some(Self {
            uri: uri.to_owned(),
            image,
            config,
            role: OriginalDeclarationRole::Class,
            site: Some(declaration.declaration_site().clone()),
            owner: None,
            object_owner: None,
            input: Some(SignatureSourceNameInput::OriginalWord(
                declaration.name_input().clone(),
            )),
            span: declaration.name_input().span(),
        })
    }
    /// Issue one procedure identity without collapsing repeated declarations.
    #[must_use]
    pub fn for_procedure(
        uri: &str,
        source: &str,
        analysis: &AnalysisResult,
        declaration: &SourceDeclarationMetadata<ProcDef>,
    ) -> Option<Self> {
        let (image, config) = Self::current_source(source, analysis)?;
        if !analysis
            .original_procedure_declarations()
            .any(|row| row == declaration)
            || declaration.name_input().source_image() != &image
            || declaration.name_input().lexer_config() != config
        {
            return None;
        }
        Some(Self {
            uri: uri.to_owned(),
            image,
            config,
            role: OriginalDeclarationRole::Procedure,
            site: Some(declaration.declaration_site().clone()),
            owner: None,
            object_owner: None,
            input: Some(SignatureSourceNameInput::OriginalWord(
                declaration.name_input().clone(),
            )),
            span: declaration.name_input().span(),
        })
    }
    /// Issue a method identity from its actual class inventory and declaration.
    /// The source word supplies readonly geometry, independently of edits.
    #[must_use]
    pub fn for_method(
        uri: &str,
        source: &str,
        analysis: &AnalysisResult,
        class: &SourceDeclarationMetadata<ClassDef>,
        method: &OriginalSourceMethodMetadata,
    ) -> Option<Self> {
        let (SignatureSourceNameInput::OriginalWord(_)
        | SignatureSourceNameInput::OriginalValue(_)) = method.original_name_input()
        else {
            return None;
        };
        let class_identity = Self::for_class(uri, source, analysis, class)?;
        if !class.metadata().original_members.declarations().any(|row| {
            row.side() == method.side()
                && row.declaration() == method.declaration()
                && row.metadata() == method.metadata()
        }) {
            return None;
        }
        let declaration = method.declaration();
        let word = declaration.original_word();
        if word.image() != &class_identity.image || word.config() != class_identity.config {
            return None;
        }
        Some(Self {
            role: OriginalDeclarationRole::Method(method.side()),
            site: Some(declaration.site().clone()),
            owner: class_identity.site.clone(),
            input: Some(declaration.original_name_input().clone()),
            span: word.span(),
            ..class_identity
        })
    }
    /// Retain an own-object worker under its actual configuration and bounded
    /// allocation. The object's class supplies neither this table nor a name.
    #[must_use]
    pub fn for_object_method(
        uri: &str,
        source: &str,
        analysis: &AnalysisResult,
        owner: &tcl_binding::command_binding::OriginalSourceObjectConfigurationTarget,
        method: &OriginalSourceMethodMetadata,
    ) -> Option<Self> {
        let (SignatureSourceNameInput::OriginalWord(_)
        | SignatureSourceNameInput::OriginalValue(_)) = method.original_name_input()
        else {
            return None;
        };
        let (image, config) = Self::current_source(source, analysis)?;
        let word = method.declaration().original_word();
        if word.image() != &image
            || word.config() != config
            || owner.site().source.source_image() != &image
            || !analysis
                .original_object_configurations()
                .any(|configuration| {
                    configuration.target() == owner
                        && configuration
                            .members()
                            .declarations()
                            .any(|row| row == method)
                })
        {
            return None;
        }
        Some(Self {
            uri: uri.to_owned(),
            image,
            config,
            role: OriginalDeclarationRole::Method(method.side()),
            site: Some(method.declaration().site().clone()),
            owner: None,
            object_owner: Some(owner.clone()),
            input: Some(method.original_name_input().clone()),
            span: word.span(),
        })
    }
    /// Issue a property identity without projecting it into a generated method.
    #[must_use]
    pub fn for_property(
        uri: &str,
        source: &str,
        analysis: &AnalysisResult,
        class: &SourceDeclarationMetadata<ClassDef>,
        property: &OriginalSourcePropertyMetadata,
    ) -> Option<Self> {
        let (SignatureSourceNameInput::OriginalWord(_)
        | SignatureSourceNameInput::OriginalValue(_)) = property.original_name_input()
        else {
            return None;
        };
        let class_identity = Self::for_class(uri, source, analysis, class)?;
        if !property.matches_producer_input(analysis) {
            return None;
        }
        if !class
            .metadata()
            .original_properties
            .declarations()
            .any(|row| row == property)
        {
            return None;
        }
        let declaration = property.declaration();
        let key = declaration.name_input();
        if key.source_image() != &class_identity.image
            || key.lexer_config() != class_identity.config
        {
            return None;
        }
        Some(Self {
            role: OriginalDeclarationRole::Property(property.side()),
            site: Some(declaration.site().clone()),
            owner: class_identity.site.clone(),
            input: Some(property.original_name_input().clone()),
            span: key.span(),
            ..class_identity
        })
    }
    /// Retain a nameless lifecycle declaration's actual keyword/body owner.
    /// This supplies source advice, without lifecycle execution or absence.
    #[must_use]
    pub fn for_special(
        uri: &str,
        source: &str,
        analysis: &AnalysisResult,
        class: &SourceDeclarationMetadata<ClassDef>,
        special: &OriginalSourceSpecialMemberMetadata,
    ) -> Option<Self> {
        let class_identity = Self::for_class(uri, source, analysis, class)?;
        if !class
            .metadata()
            .original_special_members
            .declarations()
            .any(|row| row == special)
        {
            return None;
        }
        let keyword = special.keyword_word();
        if keyword.image() != &class_identity.image || keyword.config() != class_identity.config {
            return None;
        }
        Some(Self {
            role: OriginalDeclarationRole::Special(special.side(), special.kind()),
            site: Some(special.site().clone()),
            owner: class_identity.site.clone(),
            input: None,
            span: keyword.span(),
            ..class_identity
        })
    }
    /// Reselect the genuine lifecycle syntax by its class owner and worker site.
    #[must_use]
    pub fn special_metadata<'a>(
        &self,
        analysis: &'a AnalysisResult,
    ) -> Option<&'a OriginalSourceSpecialMemberMetadata> {
        let OriginalDeclarationRole::Special(side, kind) = self.role else {
            return None;
        };
        let mut rows = self
            .class_metadata(analysis)?
            .metadata()
            .original_special_members
            .declarations()
            .filter(|row| {
                row.side() == side && row.kind() == kind && Some(row.site()) == self.site.as_ref()
            });
        let first = rows.next()?;
        rows.all(|row| row == first).then_some(first)
    }
    /// Owning URI, independent of identical source bytes in another document.
    #[must_use]
    pub fn uri(&self) -> &str {
        &self.uri
    }
    /// Independently retained complete source and channel.
    #[must_use]
    pub const fn image(&self) -> &SourceImage {
        &self.image
    }
    /// Complete independently selected scanner configuration.
    #[must_use]
    pub const fn config(&self) -> LexerConfig {
        self.config
    }
    /// Readonly declaration purpose and member side.
    #[must_use]
    pub const fn role(&self) -> OriginalDeclarationRole {
        self.role
    }
    /// Original word geometry. It grants no replacement recipe.
    #[must_use]
    pub const fn span(&self) -> Span {
        self.span
    }
    /// Actual independently retained declaration producer.
    #[must_use]
    pub const fn input(&self) -> Option<&SignatureSourceNameInput> {
        self.input.as_ref()
    }
    /// Original declaration allocation site, independently of installation.
    #[must_use]
    pub const fn site(&self) -> Option<&CommandAllocationSite> {
        self.site.as_ref()
    }
    /// Whether the identity belongs to a specific object rather than a class.
    #[must_use]
    pub const fn is_object_method(&self) -> bool {
        self.object_owner.is_some()
    }
    /// Actual current class row belonging to a class or member identity.
    #[must_use]
    pub fn class_metadata<'a>(
        &self,
        analysis: &'a AnalysisResult,
    ) -> Option<&'a SourceDeclarationMetadata<ClassDef>> {
        if self.object_owner.is_some() {
            return None;
        }
        let site = if self.role == OriginalDeclarationRole::Class {
            self.site.as_ref()?
        } else {
            self.owner.as_ref()?
        };
        let mut rows = analysis.original_class_declarations().filter(|row| {
            row.declaration_site() == site
                && row.name_input().source_image() == &self.image
                && row.name_input().lexer_config() == self.config
        });
        let first = rows.next()?;
        rows.all(|row| row == first).then_some(first)
    }
    /// Actual current procedure row at this retained declaration site.
    #[must_use]
    pub fn procedure_metadata<'a>(
        &self,
        analysis: &'a AnalysisResult,
    ) -> Option<&'a SourceDeclarationMetadata<ProcDef>> {
        if self.role != OriginalDeclarationRole::Procedure {
            return None;
        }
        let mut rows = analysis.original_procedure_declarations().filter(|row| {
            Some(row.declaration_site()) == self.site.as_ref()
                && self.input.as_ref()
                    == Some(&SignatureSourceNameInput::OriginalWord(
                        row.name_input().clone(),
                    ))
        });
        let first = rows.next()?;
        rows.all(|row| row == first).then_some(first)
    }
    /// Actual current method row without a reporting-name lookup.
    #[must_use]
    pub fn method_metadata<'a>(
        &self,
        analysis: &'a AnalysisResult,
    ) -> Option<&'a OriginalSourceMethodMetadata> {
        let OriginalDeclarationRole::Method(side) = self.role else {
            return None;
        };
        if let Some(owner) = &self.object_owner {
            let mut rows = analysis
                .original_object_configurations()
                .filter(|configuration| configuration.target() == owner)
                .flat_map(|configuration| configuration.members().declarations())
                .filter(|row| {
                    row.side() == side
                        && Some(row.declaration().site()) == self.site.as_ref()
                        && Some(row.declaration().original_name_input()) == self.input.as_ref()
                });
            let first = rows.next()?;
            return rows.next().is_none().then_some(first);
        }
        let mut rows = self
            .class_metadata(analysis)?
            .metadata()
            .original_members
            .declarations()
            .filter(|row| {
                row.side() == side
                    && Some(row.declaration().site()) == self.site.as_ref()
                    && Some(row.declaration().original_name_input()) == self.input.as_ref()
            });
        let first = rows.next()?;
        rows.all(|row| row == first).then_some(first)
    }
    /// Recheck this retained identity against the full current source/inventory.
    #[must_use]
    pub fn is_current(&self, uri: &str, source: &str, analysis: &AnalysisResult) -> bool {
        if self.uri != uri
            || Self::current_source(source, analysis).as_ref()
                != Some(&(self.image.clone(), self.config))
        {
            return false;
        }
        match self.role {
            OriginalDeclarationRole::Document => true,
            OriginalDeclarationRole::Procedure => {
                self.procedure_metadata(analysis).is_some_and(|row| {
                    Self::for_procedure(uri, source, analysis, row).as_ref() == Some(self)
                })
            }
            OriginalDeclarationRole::Class => self.class_metadata(analysis).is_some_and(|row| {
                Self::for_class(uri, source, analysis, row).as_ref() == Some(self)
            }),
            OriginalDeclarationRole::Method(_) => {
                if let Some(owner) = &self.object_owner {
                    return self.method_metadata(analysis).is_some_and(|row| {
                        Self::for_object_method(uri, source, analysis, owner, row).as_ref()
                            == Some(self)
                    });
                }
                self.class_metadata(analysis)
                    .zip(self.method_metadata(analysis))
                    .is_some_and(|(class, row)| {
                        Self::for_method(uri, source, analysis, class, row).as_ref() == Some(self)
                    })
            }
            OriginalDeclarationRole::Special(_, _) => self
                .class_metadata(analysis)
                .zip(self.special_metadata(analysis))
                .is_some_and(|(class, row)| {
                    Self::for_special(uri, source, analysis, class, row).as_ref() == Some(self)
                }),
            OriginalDeclarationRole::Property(side) => {
                self.class_metadata(analysis).is_some_and(|class| {
                    class
                        .metadata()
                        .original_properties
                        .declarations()
                        .any(|row| {
                            row.side() == side
                                && Self::for_property(uri, source, analysis, class, row).as_ref()
                                    == Some(self)
                        })
                })
            }
        }
    }
    /// Bind the independently selected document owner while rechecking the
    /// actual current metadata. This is readonly source ownership, not loading.
    #[must_use]
    pub fn owned_by(&self, uri: &str, source: &str, analysis: &AnalysisResult) -> Option<Self> {
        self.is_current(self.uri(), source, analysis).then(|| {
            let mut owned = self.clone();
            uri.clone_into(&mut owned.uri);
            owned
        })
    }
    /// Compatibility presentation key from the already selected original slot.
    /// It supplies no lookup, invocation or editing identity.
    pub fn reporting_key(&self, analysis: &AnalysisResult) -> Option<String> {
        let slot = match self.role {
            OriginalDeclarationRole::Procedure => self.procedure_metadata(analysis)?.name().slot(),
            OriginalDeclarationRole::Document => return None,
            _ => self.class_metadata(analysis)?.name().slot(),
        };
        let owner = tcl_syntax::native_string::resident_name_label(
            &tcl_syntax::naming::native_command_full_name_bytes(slot),
        );
        Some(match self.role {
            OriginalDeclarationRole::Procedure | OriginalDeclarationRole::Class => owner,
            OriginalDeclarationRole::Method(side) => tcl_model::class_members::class_member_key(
                &owner,
                &self.label(),
                side == MemberSide::ClassObject,
            ),
            OriginalDeclarationRole::Property(_) => {
                tcl_model::class_members::class_property_key(&owner, &self.label())
            }
            OriginalDeclarationRole::Special(_, kind) => match kind {
                tcl_registry::definer::DefinitionSpecialMemberKind::Constructor => {
                    tcl_model::class_members::class_constructor_key(&owner)
                }
                tcl_registry::definer::DefinitionSpecialMemberKind::Destructor => {
                    tcl_model::class_members::class_destructor_key(&owner)
                }
            },
            OriginalDeclarationRole::Document => return None,
        })
    }

    /// Compare presentation keys from the current original class snapshot.
    /// A reported member need not carry a Native method identity.
    pub fn class_reports_member_key(&self, analysis: &AnalysisResult, key: &str) -> bool {
        if self.role != OriginalDeclarationRole::Class
            || !self
                .image
                .try_text()
                .is_ok_and(|source| self.is_current(self.uri(), source, analysis))
        {
            return false;
        }
        let Some(class) = self.class_metadata(analysis) else {
            return false;
        };
        let owner = tcl_syntax::native_string::resident_name_label(
            &tcl_syntax::naming::native_command_full_name_bytes(class.name().slot()),
        );
        let metadata = class.metadata();
        metadata.methods.values().any(|member| {
            !member.name_span.is_empty()
                && tcl_model::class_members::class_member_key(&owner, &member.name, false) == key
        }) || metadata.class_methods.values().any(|member| {
            !member.name_span.is_empty()
                && tcl_model::class_members::class_member_key(&owner, &member.name, true) == key
        }) || metadata.properties.values().any(|member| {
            !member.name_span.is_empty()
                && tcl_model::class_members::class_property_key(&owner, &member.name) == key
        }) || (metadata
            .constructors
            .last()
            .is_some_and(|member| !member.name_span.is_empty())
            && tcl_model::class_members::class_constructor_key(&owner) == key)
            || (metadata
                .destructor
                .as_ref()
                .is_some_and(|member| !member.name_span.is_empty())
                && tcl_model::class_members::class_destructor_key(&owner) == key)
    }

    /// Render only after identity selection; opaque units remain distinguishable.
    #[must_use]
    pub fn label(&self) -> String {
        if let OriginalDeclarationRole::Special(_, kind) = self.role {
            return match kind {
                tcl_registry::definer::DefinitionSpecialMemberKind::Constructor => "constructor",
                tcl_registry::definer::DefinitionSpecialMemberKind::Destructor => "destructor",
            }
            .to_owned();
        }
        self.input.as_ref().map_or_else(
            || "<top-level>".to_owned(),
            |input| tcl_syntax::native_string::resident_name_label(input.bytes()),
        )
    }
}
