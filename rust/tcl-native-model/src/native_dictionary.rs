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

//! Native dictionary argument preparation, separate from variable publication.

use tcl_dialect::TclVersion;
use tcl_syntax::native_string::NativeStringProtocol;

/// Argument preprocessing selected by the actual dictionary command.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NativeDictionaryAppendInputs {
    /// Append original operands in sequence to one prepared dictionary member.
    PerOperand,
    /// Concatenate original arguments before the one member append operation.
    Concatenate(crate::native_object_append::NativeObjectCatProtocol),
}

/// Construction of a dictionary member absent at the native lookup.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NativeDictionaryMissingAppendMember {
    /// Tcl 8 appends into a fresh empty object rather than adopting its source.
    FreshEmptyReceiver,
    /// Tcl 9 adopts the original source or the prepared concatenation result.
    AdoptPreparedInput,
}

/// Publication of an existing member when the caller supplies no append input.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NativeDictionaryEmptyAppend {
    /// Select the member's native copy and put it into the prepared root.
    CopyAndPut,
    /// Keep the member and root representation; still publish the variable.
    StoreOnly,
}

/// Actual C dictionary append behavior, independent of ordinary variable append.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NativeDictionaryAppendPolicy {
    /// Preparation of supplied original argument objects.
    pub inputs: NativeDictionaryAppendInputs,
    /// Initial member object selected after a missing key.
    pub missing: NativeDictionaryMissingAppendMember,
    /// Existing-member operation for an empty argument batch.
    pub empty: NativeDictionaryEmptyAppend,
}

/// Initial generic dictionary variable lookup, before its read callbacks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NativeDictionaryVariableLookup {
    /// Existing roots only; create a missing element shell in an existing array.
    /// The initial flags-zero read treats an ordinary scalar/element clash as
    /// quiet absence; operational or name-protocol refusal remains terminal.
    ExistingRootWithElementCreation,
}

/// Original path-mutator variable publication, independent of C append/scope reads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NativeDictionaryPathPublication {
    /// C dict set/unset use their primitive read, then resolve the written name again.
    COriginalName,
    /// Jim reads normally, publishes a missing empty variable before path work,
    /// and stores the transformed root through that same original variable name.
    JimOriginalVariable,
}

/// Actual original Jim root worker, independent of C dictionary receipts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NativeDictionaryRootPurpose {
    /// Jim array set converts an existing root before testing sharing.
    ArraySet,
    /// Jim generic dict set and dictionary substitution assignment.
    VariableSet,
    /// Jim generic dict unset publishes an absent empty root first.
    VariableUnset,
    /// Dictionary substitution unset requires the existing variable.
    ExistingVariableUnset,
}

/// Sharing decision at the actual original conversion boundary.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NativeDictionaryRootSharing {
    /// `Jim_SetDictKeysVector` tests the root before `SetDictFromAny`.
    BeforeConversion,
    /// Jim array set reaches `DictSize` before `Jim_IsShared`.
    AfterConversion,
}

/// Missing-root action selected by the original worker.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NativeDictionaryMissingRoot {
    /// Array set adopts its same original input List.
    AdoptInput,
    /// Generic path mutation publishes an empty dictionary before path work.
    PublishEmpty,
    /// The MUSTEXIST unset worker refuses before creating a variable.
    RequireExisting,
}

/// Pure original Jim scheduling. It supplies no cell, header or live context.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NativeDictionaryRootProtocol {
    /// Actual root sharing boundary.
    pub sharing: NativeDictionaryRootSharing,
    /// Actual missing-root action.
    pub missing: NativeDictionaryMissingRoot,
    /// Existing children are copied before conversion and published immediately.
    pub immediate_children: bool,
}

impl crate::InvocationDialect {
    /// Native dictionary insertion order, removal order and result spelling.
    #[must_use]
    pub fn native_dictionary_layout(self) -> Option<tcl_syntax::value::NativeDictionaryLayout> {
        tcl_syntax::value::NativeDictionaryLayout::for_string_protocol(
            self.native_string_protocol()?,
        )
    }

    /// Select only the actual Jim worker. C and unknown invocations abstain.
    #[must_use]
    pub fn native_dictionary_root_protocol(
        self,
        purpose: NativeDictionaryRootPurpose,
    ) -> Option<NativeDictionaryRootProtocol> {
        (self.native_string_protocol()? == NativeStringProtocol::Jim084).then_some(())?;
        let (sharing, missing, immediate_children) = match purpose {
            NativeDictionaryRootPurpose::ArraySet => (
                NativeDictionaryRootSharing::AfterConversion,
                NativeDictionaryMissingRoot::AdoptInput,
                false,
            ),
            NativeDictionaryRootPurpose::VariableSet
            | NativeDictionaryRootPurpose::VariableUnset => (
                NativeDictionaryRootSharing::BeforeConversion,
                NativeDictionaryMissingRoot::PublishEmpty,
                true,
            ),
            NativeDictionaryRootPurpose::ExistingVariableUnset => (
                NativeDictionaryRootSharing::BeforeConversion,
                NativeDictionaryMissingRoot::RequireExisting,
                true,
            ),
        };
        Some(NativeDictionaryRootProtocol {
            sharing,
            missing,
            immediate_children,
        })
    }

    /// Select the actual set/unset path worker's publication order. This pure
    /// recipe supplies no cell, successful read, alias, object or loaded wrapper.
    #[must_use]
    pub fn native_dictionary_path_publication(self) -> Option<NativeDictionaryPathPublication> {
        match self.native_string_protocol()? {
            NativeStringProtocol::C(
                TclVersion::V8_5 | TclVersion::V8_6 | TclVersion::V9_0 | TclVersion::V9_1,
            ) => Some(NativeDictionaryPathPublication::COriginalName),
            NativeStringProtocol::Jim084 => {
                Some(NativeDictionaryPathPublication::JimOriginalVariable)
            }
            NativeStringProtocol::C(TclVersion::V8_4) => None,
        }
    }

    /// Validate the already-produced Jim dictionary-variable root bytes.
    /// This is pure list/cardinality knowledge, independently of a current
    /// cell, successful read, representation conversion or native dispatch.
    #[must_use]
    pub fn dictionary_variable_root_valid(self, root: &[u8]) -> Option<bool> {
        (self.native_string_protocol()? == NativeStringProtocol::Jim084).then_some(())?;
        Some(
            tcl_syntax::list::split_native_list_bytes(root, NativeStringProtocol::Jim084)
                .is_ok_and(|elements| elements.len() % 2 == 0),
        )
    }

    /// Original list-value ordinal selected by Jim's counted dictionary key.
    /// A duplicate key selects its last value; malformed/odd roots and missing
    /// members abstain. No value or normal-completion certificate is issued.
    #[must_use]
    pub fn dictionary_variable_value_ordinal(self, root: &[u8], index: &[u8]) -> Option<usize> {
        (self.native_string_protocol()? == NativeStringProtocol::Jim084).then_some(())?;
        let elements =
            tcl_syntax::list::split_native_list_bytes(root, NativeStringProtocol::Jim084).ok()?;
        if elements.len() % 2 != 0 {
            return None;
        }
        elements
            .as_chunks::<2>()
            .0
            .iter()
            .enumerate()
            .rev()
            .find_map(|(ordinal, pair)| (pair[0].as_ref() == index).then_some(ordinal * 2 + 1))
    }

    /// Select the actual Tcl 9 array-default command independently of the
    /// source grammar or a vendor's compatibility version.
    #[must_use]
    pub fn native_array_default_protocol(
        self,
    ) -> Option<tcl_runtime_api::NativeArrayDefaultProtocol> {
        match self.native_string_protocol()? {
            NativeStringProtocol::C(TclVersion::V9_0 | TclVersion::V9_1) => {
                Some(tcl_runtime_api::NativeArrayDefaultProtocol::Tcl9)
            }
            NativeStringProtocol::C(TclVersion::V8_4 | TclVersion::V8_5 | TclVersion::V8_6)
            | NativeStringProtocol::Jim084 => None,
        }
    }

    /// Select the native primitive GET frontier. Scripted Jim wrappers own
    /// their normal Tcl reads rather than receiving this C primitive receipt.
    #[must_use]
    pub fn native_dictionary_variable_lookup(self) -> Option<NativeDictionaryVariableLookup> {
        match self.native_string_protocol()? {
            NativeStringProtocol::C(
                TclVersion::V8_5 | TclVersion::V8_6 | TclVersion::V9_0 | TclVersion::V9_1,
            ) => Some(NativeDictionaryVariableLookup::ExistingRootWithElementCreation),
            NativeStringProtocol::C(TclVersion::V8_4) | NativeStringProtocol::Jim084 => None,
        }
    }

    /// Select C primitive member ownership. Jim dictionary append is an actual
    /// scripted procedure and grants no borrowed-member primitive capability.
    #[must_use]
    pub fn native_dictionary_append_policy(self) -> Option<NativeDictionaryAppendPolicy> {
        let inputs = self.native_dictionary_append_inputs()?;
        let (missing, empty) = match self.native_string_protocol()? {
            NativeStringProtocol::C(TclVersion::V8_5 | TclVersion::V8_6) => (
                NativeDictionaryMissingAppendMember::FreshEmptyReceiver,
                NativeDictionaryEmptyAppend::CopyAndPut,
            ),
            NativeStringProtocol::C(TclVersion::V9_0 | TclVersion::V9_1) => (
                NativeDictionaryMissingAppendMember::AdoptPreparedInput,
                NativeDictionaryEmptyAppend::StoreOnly,
            ),
            NativeStringProtocol::C(TclVersion::V8_4) | NativeStringProtocol::Jim084 => {
                return None;
            }
        };
        Some(NativeDictionaryAppendPolicy {
            inputs,
            missing,
            empty,
        })
    }

    /// Select the actual dictionary command's preprocessing owner. Vendor
    /// simulation and C8.4 command absence provide no dictionary capability.
    #[must_use]
    pub fn native_dictionary_append_inputs(self) -> Option<NativeDictionaryAppendInputs> {
        match self.native_string_protocol()? {
            NativeStringProtocol::C(TclVersion::V8_4) => None,
            NativeStringProtocol::C(TclVersion::V8_5 | TclVersion::V8_6)
            | NativeStringProtocol::Jim084 => Some(NativeDictionaryAppendInputs::PerOperand),
            NativeStringProtocol::C(TclVersion::V9_0 | TclVersion::V9_1) => Some(
                NativeDictionaryAppendInputs::Concatenate(self.native_object_cat_protocol()?),
            ),
        }
    }
}

#[cfg(test)]
mod path_publication_tests {
    #[test]
    fn original_path_publication_keeps_jim_worker_separate_from_c_lookup_frontier() {
        // Source: Jim_SetDictKeysVector's ordinary variable lookup and initial
        // missing-root store remain distinct from the C primitive GET frontier.
        // Public proof: naming.dictionary.original-path-missing-variable-publication
        // docs/design/analysis/name-resolution-proofs/dictionary-original-path-missing-variable-publication.md
        use super::NativeDictionaryPathPublication as Publication;
        for version in tcl_dialect::TclVersion::ALL {
            let dialect = crate::InvocationDialect::of_point(
                tcl_dialect::model::DialectPoint::for_tcl_version(version),
            );
            assert_eq!(
                dialect.native_dictionary_path_publication(),
                (version >= tcl_dialect::TclVersion::V8_5).then_some(Publication::COriginalName)
            );
        }
        let jim = crate::InvocationDialect::of_point(tcl_dialect::model::DialectPoint::canonical(
            tcl_dialect::model::Release::JIM_0_84,
        ));
        assert_eq!(
            jim.native_dictionary_path_publication(),
            Some(Publication::JimOriginalVariable)
        );
        assert!(jim.native_dictionary_variable_lookup().is_none());
        let mut authored_only =
            crate::InvocationDialect::of_profile(crate::test_profiles::profile("jim"));
        // Software premise: removing the actual core point withdraws the
        // native worker recipe while preserving the independently chosen family.
        authored_only.core_point = None;
        assert!(authored_only.native_dictionary_path_publication().is_none());
    }
}

#[cfg(test)]
mod root_protocol_tests {
    use super::*;
    #[test]
    fn original_jim_root_schedules_keep_path_array_and_required_unset_purposes_separate() {
        // naming.embedding.original-host-publication-and-fact-transport
        // docs/design/analysis/name-resolution-proofs/embedding-original-host-publication-and-fact-transport.md
        // Pure selected source schedules do not grant an original cell/header.
        let jim = crate::InvocationDialect::of_point(tcl_dialect::model::DialectPoint::canonical(
            tcl_dialect::model::Release::JIM_0_84,
        ));
        for purpose in [
            NativeDictionaryRootPurpose::ArraySet,
            NativeDictionaryRootPurpose::VariableSet,
            NativeDictionaryRootPurpose::VariableUnset,
            NativeDictionaryRootPurpose::ExistingVariableUnset,
        ] {
            let selected = jim.native_dictionary_root_protocol(purpose).unwrap();
            assert_eq!(
                selected.sharing,
                if purpose == NativeDictionaryRootPurpose::ArraySet {
                    NativeDictionaryRootSharing::AfterConversion
                } else {
                    NativeDictionaryRootSharing::BeforeConversion
                }
            );
            assert_eq!(
                selected.immediate_children,
                purpose != NativeDictionaryRootPurpose::ArraySet
            );
            assert_eq!(
                selected.missing,
                match purpose {
                    NativeDictionaryRootPurpose::ArraySet =>
                        NativeDictionaryMissingRoot::AdoptInput,
                    NativeDictionaryRootPurpose::VariableSet
                    | NativeDictionaryRootPurpose::VariableUnset =>
                        NativeDictionaryMissingRoot::PublishEmpty,
                    NativeDictionaryRootPurpose::ExistingVariableUnset =>
                        NativeDictionaryMissingRoot::RequireExisting,
                }
            );
            for version in tcl_dialect::TclVersion::ALL {
                let c = crate::InvocationDialect::of_point(
                    tcl_dialect::model::DialectPoint::for_tcl_version(version),
                );
                assert!(c.native_dictionary_root_protocol(purpose).is_none());
            }
            let mut unknown = jim;
            unknown.core_point = None;
            assert!(unknown.native_dictionary_root_protocol(purpose).is_none());
        }
    }
}
