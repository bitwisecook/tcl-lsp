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

//! Runtime-issued guards for speculative compiler fast paths.
//!
//! Offline code generation can name the semantic implementation it expects,
//! but it cannot know a future interpreter's mutable epochs.  The live runtime
//! therefore verifies that expected identity, snapshots the requested mutation
//! domains, and issues an opaque [`GuardToken`].  Validation compares both the
//! live identity and every snapshot.  Epoch equality alone never authorises a
//! fast path.

use std::collections::BTreeMap;
use std::error::Error;
use std::fmt;
use std::sync::atomic::AtomicU64;

const DOMAIN_COUNT: usize = 7;

// Guard tokens cross runtime ABI boundaries as bare `u64` values. They must
// therefore identify one issuance process-wide, rather than merely within one
// interpreter: otherwise two live interpreters could both issue token 1 and
// accept each other's handle when their identity and epochs happen to match.
// Zero remains reserved for ABI-level decline.
static NEXT_GUARD_TOKEN: AtomicU64 = AtomicU64::new(1);

fn allocate_guard_token(counter: &AtomicU64) -> Option<GuardToken> {
    crate::checked_counter::allocate(counter).map(GuardToken)
}

/// Identity vocabulary allocated to the registry's intrinsic IDs. The identity
/// value is the registry intrinsic's explicit stable ID.
pub const REGISTRY_INTRINSIC_IDENTITY_NAMESPACE: u32 = 1;

/// Registry definition handlers, with explicit release-semantics identities.
pub const REGISTRY_DEFINITION_IDENTITY_NAMESPACE: u32 = 2;

/// Mutable interpreter domain whose stability can protect a fast path.
///
/// `CommandEnvironment`, `Namespace` and `UnknownHandling` describe lookup
/// dependencies independently of a command's semantic identity. Runtimes track
/// the mutation epochs and actual selected-publication dependencies required by
/// each operation. Validation still checks its own command's attestation;
/// changing an unrelated binding need not invalidate that command's guard.
/// A domain mask grants neither a current command inventory nor an entered
/// activation. Operations also require their actual world and frame proofs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[repr(u8)]
pub enum GuardDomain {
    /// Lookup policy required by the selected command. WASM named guards also
    /// validate the actual publication, namespace lifetime and lookup path.
    /// Path, export, unknown-handler and imported-command withdrawal changes
    /// invalidate this domain, as do explicit object, hidden-invocation and
    /// interpreter policy barriers. Unrelated namespace birth or teardown can
    /// preserve it while invalidating the structural domains below.
    /// The VM moves it on `namespace path`, on making an interpreter safe,
    /// on `interp marktrusted` and on deleting a child interpreter.
    CommandEnvironment = 0,
    /// Namespace lookup paths and structure. Both runtimes move it on
    /// `namespace path`, namespace creation and deletion, `namespace export`,
    /// `namespace import`, `namespace forget` and `namespace unknown`. This
    /// domain can change independently of [`Self::CommandEnvironment`].
    Namespace = 1,
    /// Namespace and interpreter unknown-command handling. Both runtimes move
    /// it with [`Self::Namespace`], and when the `::unknown` command is
    /// defined, renamed or deleted (seen at the next guard check).
    UnknownHandling = 2,
    /// Variable trace registration. Variable-store intrinsics request this
    /// domain: a guard over it is issued only while no variable trace exists
    /// and stales when one is added. Other Family-B operations request their
    /// own declared domain sets.
    VariableTrace = 3,
    /// Command and execution trace registration.
    CommandTrace = 4,
    /// `TclOO` object and method dispatch state.
    ObjectDispatch = 5,
    /// Safe/child-interpreter policy and visibility.
    Interpreter = 6,
}

/// A change to the namespaces or interpreters that commands are looked up in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NamespaceEvent {
    /// A namespace was created or deleted, or its exports, imports or unknown
    /// handler changed: a name can reach something else under the same policy.
    StructureChanged,
    /// The path a lookup follows, or the policy of an interpreter, changed.
    LookupPolicyChanged,
}

impl NamespaceEvent {
    /// The domains the event moves, in both runtimes.
    #[must_use]
    pub const fn domains(self) -> &'static [GuardDomain] {
        match self {
            Self::StructureChanged => &[GuardDomain::Namespace, GuardDomain::UnknownHandling],
            Self::LookupPolicyChanged => &[
                GuardDomain::CommandEnvironment,
                GuardDomain::Namespace,
                GuardDomain::UnknownHandling,
            ],
        }
    }
}

impl GuardDomain {
    const fn index(self) -> usize {
        self as usize
    }
}

/// A compact set of [`GuardDomain`] values.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct GuardDomains(u16);

impl GuardDomains {
    /// The empty set, which is not a legal guard request.
    pub const EMPTY: Self = Self(0);

    /// A set containing one domain.
    #[must_use]
    pub const fn one(domain: GuardDomain) -> Self {
        Self(1_u16 << domain as u8)
    }

    /// Decode the compact domain mask used by the code-generation ABI.
    ///
    /// Unknown high bits are rejected so a newer compiler cannot silently ask
    /// an older runtime to guard less state than intended.
    #[must_use]
    pub const fn from_bits(bits: u16) -> Option<Self> {
        let known = (1_u16 << DOMAIN_COUNT) - 1;
        if bits & !known == 0 {
            Some(Self(bits))
        } else {
            None
        }
    }

    /// Compact stable representation for ABI transport.
    #[must_use]
    pub const fn bits(self) -> u16 {
        self.0
    }

    /// Add a domain to this set.
    #[must_use]
    pub const fn with(mut self, domain: GuardDomain) -> Self {
        self.0 |= 1_u16 << domain as u8;
        self
    }

    /// Whether this set contains `domain`.
    #[must_use]
    pub const fn contains(self, domain: GuardDomain) -> bool {
        self.0 & (1_u16 << domain as u8) != 0
    }

    /// Every domain of either set.
    #[must_use]
    pub const fn union(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    /// Whether this set contains every domain of `required`.
    #[must_use]
    pub const fn covers(self, required: Self) -> bool {
        self.0 & required.0 == required.0
    }

    /// Whether no domains were selected.
    #[must_use]
    pub const fn is_empty(self) -> bool {
        self.0 == 0
    }
}

/// Stable semantic identity embedded by offline-generated code.
///
/// `namespace` allocates an identity vocabulary (for example, registry
/// intrinsic IDs); `value` identifies one implementation contract within it.
/// The runtime maps its live implementation to this stable identity.  It must
/// never derive identity solely from a command spelling or mutation epoch.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct GuardIdentity {
    namespace: u32,
    value: u64,
}

impl GuardIdentity {
    /// Construct a stable identity. Namespace zero is reserved as invalid.
    #[must_use]
    pub const fn new(namespace: u32, value: u64) -> Self {
        Self { namespace, value }
    }

    /// Identity of one registry-owned intrinsic stable ID.
    #[must_use]
    pub const fn registry_intrinsic(stable_id: u32) -> Self {
        Self::new(REGISTRY_INTRINSIC_IDENTITY_NAMESPACE, stable_id as u64)
    }

    /// Identity of one registry intrinsic under a release-semantics contract.
    ///
    /// The registry owns `semantics_key`; packing it beside the stable
    /// intrinsic ID prevents generated code for one runtime behaviour from
    /// entering a live implementation of another.
    #[must_use]
    pub const fn registry_intrinsic_with_semantics(stable_id: u32, semantics_key: u32) -> Self {
        if semantics_key == 0 {
            return Self::registry_intrinsic(stable_id);
        }
        Self::new(
            REGISTRY_INTRINSIC_IDENTITY_NAMESPACE,
            ((stable_id as u64) << 32) | semantics_key as u64,
        )
    }

    /// Identity of the registry's original procedure-definition contract.
    #[must_use]
    pub const fn registry_definition(semantics_key: u32) -> Self {
        Self::new(REGISTRY_DEFINITION_IDENTITY_NAMESPACE, semantics_key as u64)
    }

    /// The stable intrinsic ID a registry identity was built from, or `None`
    /// for an identity of another vocabulary. Inverts both
    /// [`Self::registry_intrinsic`] and
    /// [`Self::registry_intrinsic_with_semantics`]: a packed identity carries
    /// the ID in its high half, a bare one is the ID itself.
    #[must_use]
    pub fn registry_stable_id(self) -> Option<u32> {
        if self.namespace != REGISTRY_INTRINSIC_IDENTITY_NAMESPACE {
            return None;
        }
        let packed = self.value >> 32;
        u32::try_from(if packed == 0 { self.value } else { packed }).ok()
    }

    /// The identity-vocabulary namespace.
    #[must_use]
    pub const fn namespace(self) -> u32 {
        self.namespace
    }

    /// The identity within its vocabulary.
    #[must_use]
    pub const fn value(self) -> u64 {
        self.value
    }

    const fn is_valid(self) -> bool {
        self.namespace != 0
    }
}

/// Opaque handle to one runtime-verified guard snapshot.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct GuardToken(u64);

impl GuardToken {
    /// Reconstruct a token supplied over an ABI boundary.
    ///
    /// This does not make the token valid: [`GuardManager`] accepts only a
    /// currently-issued token from its own table.
    #[must_use]
    pub const fn from_raw(raw: u64) -> Self {
        Self(raw)
    }

    /// Stable scalar representation for an ABI transport.
    #[must_use]
    pub const fn raw(self) -> u64 {
        self.0
    }
}

/// Why a runtime could not issue a guard token.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GuardError {
    /// A guard must protect at least one mutable domain.
    EmptyDomains,
    /// The requested stable identity is invalid or has no live implementation.
    IdentityUnavailable,
    /// The live implementation does not have the identity expected by codegen.
    IdentityMismatch,
    /// The requested domains leave out one the identity's family requires.
    DomainsInsufficient,
    /// Live mutable state does not satisfy a fast path's entry prerequisites.
    PrerequisiteUnsatisfied,
    /// At least one requested domain has been permanently poisoned.
    Poisoned,
    /// The token sequence was exhausted and the manager was poisoned.
    TokenExhausted,
}

impl fmt::Display for GuardError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::EmptyDomains => "a guard must protect at least one domain",
            Self::IdentityUnavailable => "the live guard identity is unavailable",
            Self::IdentityMismatch => "the live implementation identity does not match",
            Self::DomainsInsufficient => "the requested domains omit one the identity requires",
            Self::PrerequisiteUnsatisfied => "live state does not satisfy guard prerequisites",
            Self::Poisoned => "a requested guard domain is poisoned",
            Self::TokenExhausted => "the guard token sequence is exhausted",
        })
    }
}

impl Error for GuardError {}

#[derive(Debug, Clone, Copy, Default)]
struct DomainState {
    epoch: u64,
    poisoned: bool,
}

#[derive(Debug, Clone)]
struct GuardRecord {
    identity: GuardIdentity,
    domains: GuardDomains,
    epochs: [u64; DOMAIN_COUNT],
}

/// Per-interpreter guard state and live-token table.
///
/// Mutation counters use checked arithmetic. Exhaustion poisons the affected
/// domain permanently, rather than wrapping to an old value and resurrecting a
/// stale token. Token exhaustion poisons the whole manager for the same reason.
#[derive(Debug)]
pub struct GuardManager {
    domains: [DomainState; DOMAIN_COUNT],
    tokens: BTreeMap<u64, GuardRecord>,
    poisoned: bool,
}

impl Default for GuardManager {
    fn default() -> Self {
        Self {
            domains: [DomainState::default(); DOMAIN_COUNT],
            tokens: BTreeMap::new(),
            poisoned: false,
        }
    }
}

impl GuardManager {
    /// Observe this actual manager's mutation epoch without issuing a guard.
    /// Poisoned state is unavailable. Equality grants no implementation,
    /// activation, frame, operation, or native object authority.
    #[must_use]
    pub fn domain_epoch(&self, domain: GuardDomain) -> Option<u64> {
        let state = self.domains[domain.index()];
        (!self.poisoned && !state.poisoned).then_some(state.epoch)
    }

    /// Verify a live identity and issue a token over the selected domains.
    ///
    /// `observed` must come from live runtime resolution. `None` means the
    /// runtime cannot prove that the requested implementation is installed.
    pub fn prepare(
        &mut self,
        expected: GuardIdentity,
        observed: Option<GuardIdentity>,
        domains: GuardDomains,
    ) -> Result<GuardToken, GuardError> {
        if domains.is_empty() {
            return Err(GuardError::EmptyDomains);
        }
        if !expected.is_valid() || observed.is_none() {
            return Err(GuardError::IdentityUnavailable);
        }
        if observed != Some(expected) {
            return Err(GuardError::IdentityMismatch);
        }
        if self.poisoned
            || GuardDomain::ALL
                .iter()
                .any(|domain| domains.contains(*domain) && self.domains[domain.index()].poisoned)
        {
            return Err(GuardError::Poisoned);
        }
        let Some(token) = allocate_guard_token(&NEXT_GUARD_TOKEN) else {
            self.poison_all();
            return Err(GuardError::TokenExhausted);
        };
        let mut epochs = [0; DOMAIN_COUNT];
        for domain in GuardDomain::ALL {
            if domains.contains(domain) {
                epochs[domain.index()] = self.domains[domain.index()].epoch;
            }
        }
        self.tokens.insert(
            token.0,
            GuardRecord {
                identity: expected,
                domains,
                epochs,
            },
        );
        Ok(token)
    }

    /// Validate a token against the current live implementation identity.
    #[must_use]
    pub fn check(&self, token: GuardToken, observed: Option<GuardIdentity>) -> bool {
        if self.poisoned {
            return false;
        }
        let Some(record) = self.tokens.get(&token.0) else {
            return false;
        };
        if observed != Some(record.identity) {
            return false;
        }
        GuardDomain::ALL.iter().all(|domain| {
            !record.domains.contains(*domain)
                || (!self.domains[domain.index()].poisoned
                    && record.epochs[domain.index()] == self.domains[domain.index()].epoch)
        })
    }

    /// Validate a token for one exact expected identity.
    ///
    /// An ABI caller must not be able to reuse a valid token issued for one
    /// intrinsic form to admit another form that happens to resolve to the
    /// same command head.
    #[must_use]
    pub fn check_expected(
        &self,
        token: GuardToken,
        expected: GuardIdentity,
        observed: Option<GuardIdentity>,
    ) -> bool {
        self.tokens
            .get(&token.0)
            .is_some_and(|record| record.identity == expected)
            && self.check(token, observed)
    }

    /// Release a live token. Returns `false` for stale or already-released input.
    pub fn release(&mut self, token: GuardToken) -> bool {
        self.tokens.remove(&token.0).is_some()
    }

    /// Invalidate every token that snapshots a domain `event` moves.
    pub fn on_namespace_event(&mut self, event: NamespaceEvent) {
        for &domain in event.domains() {
            self.invalidate(domain);
        }
    }

    /// Invalidate every token that snapshots `domain`.
    pub fn invalidate(&mut self, domain: GuardDomain) {
        let state = &mut self.domains[domain.index()];
        match state.epoch.checked_add(1) {
            Some(epoch) => state.epoch = epoch,
            None => state.poisoned = true,
        }
    }

    /// Permanently poison one domain when mutation coverage becomes uncertain.
    pub fn poison(&mut self, domain: GuardDomain) {
        self.domains[domain.index()].poisoned = true;
    }

    /// Permanently disable all tokens and token issuance.
    pub fn poison_all(&mut self) {
        self.poisoned = true;
        self.tokens.clear();
    }

    /// Number of currently live tokens, primarily for lifecycle diagnostics.
    #[must_use]
    pub fn active_token_count(&self) -> usize {
        self.tokens.len()
    }
}

/// Guard snapshots bound to the exact live allocation selected at issuance.
/// Equal semantic identities on replacement allocations cannot revive a token.
#[derive(Debug)]
pub struct OwnedGuardManager<Owner, Data = ()> {
    epochs: GuardManager,
    owners: BTreeMap<GuardToken, (Owner, Data)>,
}

impl<Owner: PartialEq, Data: Default> OwnedGuardManager<Owner, Data> {
    /// Observe the current unpoisoned domain epoch without issuing a guard.
    /// This delegates currency to the same kernel used by owned guard checks.
    #[must_use]
    pub fn domain_epoch(&self, domain: GuardDomain) -> Option<u64> {
        self.epochs.domain_epoch(domain)
    }

    /// Retain the supplied epoch kernel and start with no issued owners.
    #[must_use]
    pub fn new(epochs: GuardManager) -> Self {
        Self {
            epochs,
            owners: BTreeMap::new(),
        }
    }

    /// Verify semantic identity and capture its independently resolved owner.
    ///
    /// # Errors
    /// Returns the epoch kernel's identity, domain, or exhaustion failure.
    pub fn prepare(
        &mut self,
        expected: GuardIdentity,
        observed: Option<GuardIdentity>,
        domains: GuardDomains,
        owner: Owner,
    ) -> Result<GuardToken, GuardError> {
        let token = self.epochs.prepare(expected, observed, domains)?;
        self.owners.insert(token, (owner, Data::default()));
        Ok(token)
    }

    /// The data the issuing owner retained with one live token.
    #[must_use]
    pub fn data(&self, token: GuardToken) -> Option<&Data> {
        self.owners.get(&token).map(|(_, data)| data)
    }

    /// Retain owner data with one live token; it is released with the token.
    pub fn data_mut(&mut self, token: GuardToken) -> Option<&mut Data> {
        self.owners.get_mut(&token).map(|(_, data)| data)
    }

    /// Verify the original owner, semantic identity, and selected epochs.
    #[must_use]
    pub fn check(&self, token: GuardToken, observed: Option<GuardIdentity>, owner: &Owner) -> bool {
        self.owners
            .get(&token)
            .is_some_and(|(issued, _)| issued == owner)
            && self.epochs.check(token, observed)
    }

    /// Verify one expected semantic form on the exact original allocation.
    #[must_use]
    pub fn check_expected(
        &self,
        token: GuardToken,
        expected: GuardIdentity,
        observed: Option<GuardIdentity>,
        owner: &Owner,
    ) -> bool {
        self.owners
            .get(&token)
            .is_some_and(|(issued, _)| issued == owner)
            && self.epochs.check_expected(token, expected, observed)
    }

    /// Release the allocation receipt and epoch snapshot together.
    pub fn release(&mut self, token: GuardToken) -> bool {
        self.owners.remove(&token);
        self.epochs.release(token)
    }

    /// Invalidate every snapshot that depends on a domain `event` moves.
    pub fn on_namespace_event(&mut self, event: NamespaceEvent) {
        self.epochs.on_namespace_event(event);
    }

    /// Permanently refuse snapshots and issuance in an exhausted owner domain.
    pub fn poison(&mut self, domain: GuardDomain) {
        self.epochs.poison(domain);
    }

    /// Invalidate every snapshot that depends on the selected domain.
    pub fn invalidate(&mut self, domain: GuardDomain) {
        self.epochs.invalidate(domain);
    }
}

impl GuardDomain {
    const ALL: [Self; DOMAIN_COUNT] = [
        Self::CommandEnvironment,
        Self::Namespace,
        Self::UnknownHandling,
        Self::VariableTrace,
        Self::CommandTrace,
        Self::ObjectDispatch,
        Self::Interpreter,
    ];
}

#[cfg(test)]
mod tests {
    use super::*;

    const EXPECTED: GuardIdentity = GuardIdentity::new(1, 17);
    const OTHER: GuardIdentity = GuardIdentity::new(1, 18);
    const COMMAND: GuardDomains = GuardDomains::one(GuardDomain::CommandEnvironment);

    /// #2937
    #[test]
    fn a_namespace_event_moves_its_lookup_domains_alone() {
        for event in [
            NamespaceEvent::StructureChanged,
            NamespaceEvent::LookupPolicyChanged,
        ] {
            let mut manager = GuardManager::default();
            let tokens = GuardDomain::ALL.map(|domain| {
                manager
                    .prepare(EXPECTED, Some(EXPECTED), GuardDomains::one(domain))
                    .unwrap()
            });
            manager.on_namespace_event(event);
            for (domain, token) in GuardDomain::ALL.into_iter().zip(tokens) {
                assert_eq!(
                    manager.check(token, Some(EXPECTED)),
                    !event.domains().contains(&domain),
                    "{event:?} {domain:?}"
                );
            }
        }
        assert!(
            !NamespaceEvent::StructureChanged
                .domains()
                .contains(&GuardDomain::CommandEnvironment)
        );
    }

    #[test]
    fn descriptive_domain_epoch_tracks_mutation_and_rejects_poison() {
        // Software currency: naming.numeric.original-capi-scalar-publication-width
        // docs/design/analysis/name-resolution-proofs/numeric-original-capi-scalar-publication-width.md
        let mut kernel = GuardManager::default();
        let domain = GuardDomain::Interpreter;
        let before = kernel.domain_epoch(domain).unwrap();
        kernel.invalidate(domain);
        assert_ne!(kernel.domain_epoch(domain).unwrap(), before);
        kernel.poison(domain);
        assert_eq!(kernel.domain_epoch(domain), None);
        let mut owned = OwnedGuardManager::<u64>::new(GuardManager::default());
        let before = owned.domain_epoch(domain).unwrap();
        owned.invalidate(domain);
        assert_ne!(owned.domain_epoch(domain).unwrap(), before);
        assert_eq!(owned.epochs.active_token_count(), 0);
    }

    #[test]
    fn owned_guards_cannot_rebind_equal_semantics_to_another_allocation() {
        let mut manager: OwnedGuardManager<_> = OwnedGuardManager::new(GuardManager::default());
        let domains = GuardDomains::one(GuardDomain::Interpreter);
        let token = manager
            .prepare(EXPECTED, Some(EXPECTED), domains, 7_u64)
            .unwrap();
        assert!(manager.check(token, Some(EXPECTED), &7));
        assert!(!manager.check(token, Some(EXPECTED), &8));
        let replacement = manager
            .prepare(EXPECTED, Some(EXPECTED), domains, 8)
            .unwrap();
        assert!(manager.check_expected(replacement, EXPECTED, Some(EXPECTED), &8));
        assert!(!manager.check_expected(token, EXPECTED, Some(EXPECTED), &8));
        assert!(!manager.check_expected(token, OTHER, Some(EXPECTED), &7));
        manager.invalidate(GuardDomain::Interpreter);
        assert!(!manager.check(token, Some(EXPECTED), &7));
        assert!(!manager.check(replacement, Some(EXPECTED), &8));
        assert!(manager.release(token));
        assert!(!manager.release(token));
    }

    #[test]
    fn smoke_identity_is_checked_at_issue_and_validation() {
        let mut manager = GuardManager::default();
        assert_eq!(
            manager.prepare(EXPECTED, Some(OTHER), COMMAND),
            Err(GuardError::IdentityMismatch)
        );
        let token = manager.prepare(EXPECTED, Some(EXPECTED), COMMAND).unwrap();
        assert!(manager.check(token, Some(EXPECTED)));
        assert!(!manager.check(token, Some(OTHER)));
        assert!(!manager.check(token, None));
    }

    #[test]
    fn mutation_stales_only_tokens_covering_that_domain() {
        let mut manager = GuardManager::default();
        let command = manager.prepare(EXPECTED, Some(EXPECTED), COMMAND).unwrap();
        let traces = manager
            .prepare(
                EXPECTED,
                Some(EXPECTED),
                GuardDomains::one(GuardDomain::CommandTrace),
            )
            .unwrap();
        manager.invalidate(GuardDomain::CommandEnvironment);
        assert!(!manager.check(command, Some(EXPECTED)));
        assert!(manager.check(traces, Some(EXPECTED)));
    }

    #[test]
    fn release_is_exact_and_cannot_be_reused() {
        let mut manager = GuardManager::default();
        let token = manager.prepare(EXPECTED, Some(EXPECTED), COMMAND).unwrap();
        assert_eq!(manager.active_token_count(), 1);
        assert!(manager.release(token));
        assert!(!manager.release(token));
        assert!(!manager.check(token, Some(EXPECTED)));
        assert_eq!(manager.active_token_count(), 0);
    }

    #[test]
    fn token_from_another_manager_is_rejected() {
        let mut first = GuardManager::default();
        let mut second = GuardManager::default();
        let first_token = first.prepare(EXPECTED, Some(EXPECTED), COMMAND).unwrap();
        let second_token = second.prepare(EXPECTED, Some(EXPECTED), COMMAND).unwrap();

        assert_ne!(first_token, second_token);
        assert!(first.check(first_token, Some(EXPECTED)));
        assert!(second.check(second_token, Some(EXPECTED)));
        assert!(!first.check(second_token, Some(EXPECTED)));
        assert!(!second.check(first_token, Some(EXPECTED)));
        assert!(!first.release(second_token));
        assert!(!second.release(first_token));
    }

    #[test]
    fn domain_poisoning_fails_closed() {
        let mut manager = GuardManager::default();
        let token = manager.prepare(EXPECTED, Some(EXPECTED), COMMAND).unwrap();
        manager.poison(GuardDomain::CommandEnvironment);
        assert!(!manager.check(token, Some(EXPECTED)));
        assert_eq!(
            manager.prepare(EXPECTED, Some(EXPECTED), COMMAND),
            Err(GuardError::Poisoned)
        );
    }

    #[test]
    fn a_registry_identity_names_its_intrinsic_in_both_forms() {
        assert_eq!(
            GuardIdentity::registry_intrinsic(0x0306).registry_stable_id(),
            Some(0x0306)
        );
        let packed = GuardIdentity::registry_intrinsic_with_semantics(0x0306, (0x0306 << 16) | 2);
        assert_eq!(packed.registry_stable_id(), Some(0x0306));
        assert_eq!(GuardIdentity::new(2, 0x0306).registry_stable_id(), None);
        assert_eq!(
            GuardIdentity::new(2, 0x0306 << 32).registry_stable_id(),
            None
        );
    }

    #[test]
    fn a_set_covers_exactly_the_domains_it_contains() {
        let variable = GuardDomains::one(GuardDomain::VariableTrace);
        let both = COMMAND.union(variable);
        assert!(both.covers(COMMAND) && both.covers(variable) && both.covers(both));
        assert!(!COMMAND.covers(both) && !variable.covers(COMMAND));
        assert!(COMMAND.covers(GuardDomains::EMPTY));
        assert_eq!(COMMAND.union(GuardDomains::EMPTY), COMMAND);
    }

    #[test]
    fn counter_exhaustion_cannot_resurrect_old_tokens() {
        let mut manager = GuardManager::default();
        let token = manager.prepare(EXPECTED, Some(EXPECTED), COMMAND).unwrap();
        manager.domains[GuardDomain::CommandEnvironment.index()].epoch = u64::MAX;
        manager.invalidate(GuardDomain::CommandEnvironment);
        assert!(!manager.check(token, Some(EXPECTED)));

        let exhausted = AtomicU64::new(u64::MAX);
        assert_eq!(allocate_guard_token(&exhausted), None);

        // The same failure path used by `prepare` poisons the affected manager;
        // keep the process-global allocator intact so this test is isolated.
        let mut manager = GuardManager::default();
        if allocate_guard_token(&exhausted).is_none() {
            manager.poison_all();
        }
        assert!(manager.poisoned);
        assert_eq!(manager.active_token_count(), 0);
    }
}
