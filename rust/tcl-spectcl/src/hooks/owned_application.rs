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

//! The owned application closed consumer.
//!
//! One worker thread answers the selected pack-hook folds with an owned
//! evaluator, retires that evaluator, then admits the rewritten candidate and
//! runs it once in a private VM. Only detached bytes and a lineage receipt
//! leave the worker. The transcript shows that the restricted candidate ran;
//! the folds' authority is the ordinary O129 selection plus a quiet private
//! hook host, and no runtime-backed original is cross-checked.

use std::sync::Arc;

use tcl_compiler::optimiser::closed_consumer::{
    ApplicationRewritePlan, ApplicationText, MIN_CLOSED_STACK_BYTES, SelectedApplicationFold,
    select_application_folds,
};
use tcl_registry::pack_hooks;
use tcl_registry::{CommandRegistry, RegistrySemanticKey};
use tcl_runtime_api::closed_native_consumer::{
    ClosedNativeBackend, ClosedNativeConsumerOwner, ClosedNativeState, ClosedSourceOutput,
    ClosedSourceRefusal, ClosedSourceTranscript,
};
use tcl_spec_hooks::HostConfig;
use tcl_spec_hooks::private_application::PrivateApplicationVm;

use super::owned_evaluator::{
    InstallHost, OWNED_PROFILE, OwnedApplicationEvaluator, OwnedFoldLineage,
};
use crate::install::OwnedHookRegistry;
use crate::pack::PackSet;

/// What vouches for each replaced value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FoldAuthority {
    /// The ordinary O129 fold gates selected the call and the pack hook
    /// answered on a private host that stayed quiet.
    O129GatesWithQuietHost,
}

/// Lineage of one owned execution, detached from every engine.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OwnedApplicationReceipt {
    /// The private registry's semantic key.
    pub registry: RegistrySemanticKey,
    /// The installed program behind each replaced substitution, in order.
    pub folds: Vec<OwnedFoldLineage>,
    /// The authority for every replaced value.
    pub authority: FoldAuthority,
    /// Whether a runtime-backed original command was also checked; it never
    /// is, since only the candidate executes.
    pub runtime_cross_checked: bool,
}

/// The detached transcript and rewritten source, with their receipt.
#[derive(Debug)]
pub struct OwnedApplicationExecution {
    /// What the private VM wrote and the candidate it ran.
    pub output: ClosedSourceOutput,
    /// Where each replaced value came from.
    pub receipt: OwnedApplicationReceipt,
}

/// Answer the packs' hooks for `source` under a private `tcl9.1` registry,
/// rewrite the answered substitutions, and run the admitted candidate once in
/// a private VM on its own worker thread.
///
/// # Errors
/// Refuses an unavailable worker, profile, bootstrap or hook plan; the
/// private-store bound (`Budget`); unsupported or unanswered source; any
/// candidate outside the admitted inventory or returned-code closure; any
/// drift of the evaluator, registry, compiler or VM state; and any execution
/// other than a normal completion within its limits.
pub fn execute_owned_application_source(
    packs: &PackSet,
    source: String,
) -> Result<OwnedApplicationExecution, ClosedSourceRefusal> {
    let stack = usize::try_from(MIN_CLOSED_STACK_BYTES).map_err(|_| ClosedSourceRefusal::Budget)?;
    let packs = packs.clone();
    std::thread::Builder::new()
        .stack_size(stack)
        .name("owned-application-consumer".into())
        .spawn(move || owned_execution(&packs, &source, pack_hooks::install_host))
        .map_err(|_| ClosedSourceRefusal::Execution)?
        .join()
        .map_err(|_| ClosedSourceRefusal::Execution)?
}

fn owned_profile() -> Result<&'static tcl_dialect::DialectProfile, ClosedSourceRefusal> {
    tcl_registry::model::ingress::resolve_known_environment(OWNED_PROFILE)
        .and_then(|environment| environment.catalogue_profile())
        .ok_or(ClosedSourceRefusal::NativeContext)
}

fn owned_execution(
    packs: &PackSet,
    source: &str,
    install: InstallHost,
) -> Result<OwnedApplicationExecution, ClosedSourceRefusal> {
    let profile = owned_profile()?;
    let installed = crate::install::bounded_owned_hook_registry(profile, packs)
        .ok_or(ClosedSourceRefusal::Budget)?;
    let registry = Arc::clone(installed.registry());
    let answered = answer_phase(installed, source, profile, install)?;
    execution_phase(&registry, profile, source, answered)
}

type Answers = Vec<(SelectedApplicationFold, String)>;

/// Phase one's result: the answers, their receipt and the exact store that
/// answered them. Content-equal stores are not interchangeable.
struct Answered {
    answers: Answers,
    receipt: OwnedApplicationReceipt,
    store: *const CommandRegistry,
}

/// Phase one: select, answer and record lineage, then retire the evaluator
/// and prove the thread holds no hook host.
fn answer_phase(
    installed: Arc<OwnedHookRegistry>,
    source: &str,
    profile: &'static tcl_dialect::DialectProfile,
    install: InstallHost,
) -> Result<Answered, ClosedSourceRefusal> {
    let owner = OwnedApplicationEvaluator::new(installed, HostConfig::default(), install)?;
    let selected = select_application_folds(source, owner.registry().facts(), profile)?;
    let mut answers = Vec::new();
    let mut folds = Vec::new();
    for fold in selected {
        if let Some((value, lineage)) = owner.answer(fold.request())? {
            answers.push((fold, value));
            folds.push(lineage);
        }
    }
    owner.check_current()?;
    let registry = owner.registry().snapshot().semantic_key();
    let store = std::ptr::from_ref(owner.registry());
    drop(owner);
    if pack_hooks::has_host() {
        return Err(ClosedSourceRefusal::NativeContext);
    }
    Ok(Answered {
        answers,
        receipt: OwnedApplicationReceipt {
            registry,
            folds,
            authority: FoldAuthority::O129GatesWithQuietHost,
            runtime_cross_checked: false,
        },
        store,
    })
}

/// Phase two: deny every evaluator on this thread, plan and restrict the
/// candidate, and drive the closed-consumer owner to one execution.
fn execution_phase(
    registry: &Arc<CommandRegistry>,
    profile: &'static tcl_dialect::DialectProfile,
    source: &str,
    answered: Answered,
) -> Result<OwnedApplicationExecution, ClosedSourceRefusal> {
    let backend = application_backend(registry, profile, source, &answered)?;
    let receipt = answered.receipt;
    let candidate = backend.plan.candidate().to_owned();
    let output = {
        let owner = ClosedNativeConsumerOwner::new(backend)?;
        let scope = owner.scope()?;
        let rewrite = scope.select(candidate)?;
        owner.execute(rewrite)?
    };
    Ok(OwnedApplicationExecution { output, receipt })
}

fn application_backend(
    registry: &Arc<CommandRegistry>,
    profile: &'static tcl_dialect::DialectProfile,
    source: &str,
    answered: &Answered,
) -> Result<ApplicationBackend, ClosedSourceRefusal> {
    if pack_hooks::has_host() || !pack_hooks::deny_external_evaluators_on_private_thread() {
        return Err(ClosedSourceRefusal::NativeContext);
    }
    if !std::ptr::eq(Arc::as_ptr(registry), answered.store)
        || registry.snapshot().semantic_key() != answered.receipt.registry
    {
        return Err(ClosedSourceRefusal::Currency);
    }
    let plan = ApplicationRewritePlan::new(source, registry.facts(), profile, &answered.answers)?;
    // The candidate's inventory restricts the VM before the owner exists.
    let vm = PrivateApplicationVm::new(
        registry,
        plan.registry_key(),
        plan.candidate(),
        plan.command_names().to_vec(),
        plan.scalar_names().to_vec(),
    )?;
    Ok(ApplicationBackend {
        plan,
        registry: Arc::clone(registry),
        vm,
    })
}

struct ApplicationBackend {
    plan: ApplicationRewritePlan,
    registry: Arc<CommandRegistry>,
    vm: PrivateApplicationVm,
}

impl ClosedNativeBackend for ApplicationBackend {
    type Currency = RegistrySemanticKey;

    fn original_source(&self) -> &str {
        self.plan.source()
    }

    fn capture_closed_state(
        &self,
    ) -> Result<ClosedNativeState<RegistrySemanticKey>, ClosedSourceRefusal> {
        let entry = self.vm.capture_state()?;
        if !pack_hooks::private_thread_evaluators_are_closed() {
            return Err(ClosedSourceRefusal::NativeContext);
        }
        let currency = self.registry.snapshot().semantic_key();
        if &currency != self.plan.registry_key() {
            return Err(ClosedSourceRefusal::Currency);
        }
        Ok(ClosedNativeState { entry, currency })
    }

    fn validate_rewrite(&self, candidate: &str) -> Result<(), ClosedSourceRefusal> {
        self.plan
            .accepts(candidate, self.registry.facts())
            .map(|_| ())
    }

    fn execute_owned(
        self,
        candidate: String,
    ) -> Result<ClosedSourceTranscript, ClosedSourceRefusal> {
        // The original corresponds but cannot run: its pack commands have no
        // binding in the private VM.
        if self.plan.accepts(&candidate, self.registry.facts())? == ApplicationText::Original {
            return Err(ClosedSourceRefusal::Selection);
        }
        let prepared = self.vm.prepare(&candidate)?;
        self.vm.execute(prepared)
    }
}
