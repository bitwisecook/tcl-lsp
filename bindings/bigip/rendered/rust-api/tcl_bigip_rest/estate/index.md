# Module estate

<!-- Generated with render-rust-reference.py. -->

[Rust manual](../../../rust.md)

Expand description

Plans and coordinates application changes across BIG-IP authorities.

<a name="structs"></a>

## Structs

[Allocation](struct.Allocation.md "struct tcl_bigip_rest::estate::Allocation")

[Authority](struct.Authority.md "struct tcl_bigip_rest::estate::Authority")

[Coordinator](struct.Coordinator.md "struct tcl_bigip_rest::estate::Coordinator")

Compatibility name for the estate virtual transaction. A journalled transaction over an estate plan. Each backend controls its local transaction boundary. On failure, restore verified changes in reverse dependency order and preserve dependencies of unresolved steps.

[DurableJournal](struct.DurableJournal.md "struct tcl_bigip_rest::estate::DurableJournal")

A coordinator session backed by an encrypted local database.

[Journal](struct.Journal.md "struct tcl_bigip_rest::estate::Journal")

[Manifest](struct.Manifest.md "struct tcl_bigip_rest::estate::Manifest")

[Object](struct.Object.md "struct tcl_bigip_rest::estate::Object")

[Plan](struct.Plan.md "struct tcl_bigip_rest::estate::Plan")

[PlanStep](struct.PlanStep.md "struct tcl_bigip_rest::estate::PlanStep")

[PreviewStep](struct.PreviewStep.md "struct tcl_bigip_rest::estate::PreviewStep")

[Retirement](struct.Retirement.md "struct tcl_bigip_rest::estate::Retirement")

[RetirementCandidate](struct.RetirementCandidate.md "struct tcl_bigip_rest::estate::RetirementCandidate")

[RetirementInventory](struct.RetirementInventory.md "struct tcl_bigip_rest::estate::RetirementInventory")

[RetirementObject](struct.RetirementObject.md "struct tcl_bigip_rest::estate::RetirementObject")

[Router](struct.Router.md "struct tcl_bigip_rest::estate::Router")

Route each configuration authority to its explicitly bound worker.

[Site](struct.Site.md "struct tcl_bigip_rest::estate::Site")

[VirtualTransaction](struct.VirtualTransaction.md "struct tcl_bigip_rest::estate::VirtualTransaction")

A journalled transaction over an estate plan. Each backend controls its local transaction boundary. On failure, restore verified changes in reverse dependency order and preserve dependencies of unresolved steps.

[WeightedTarget](struct.WeightedTarget.md "struct tcl_bigip_rest::estate::WeightedTarget")

<a name="enums"></a>

## Enums

[AuthorityKind](enum.AuthorityKind.md "enum tcl_bigip_rest::estate::AuthorityKind")

[Error](enum.Error.md "enum tcl_bigip_rest::estate::Error")

[JournalError](enum.JournalError.md "enum tcl_bigip_rest::estate::JournalError")

[Mode](enum.Mode.md "enum tcl_bigip_rest::estate::Mode")

[PlanError](enum.PlanError.md "enum tcl_bigip_rest::estate::PlanError")

[PreviewAction](enum.PreviewAction.md "enum tcl_bigip_rest::estate::PreviewAction")

[StepState](enum.StepState.md "enum tcl_bigip_rest::estate::StepState")

[SweepResult](enum.SweepResult.md "enum tcl_bigip_rest::estate::SweepResult")

<a name="traits"></a>

## Traits

[Backend](trait.Backend.md "trait tcl_bigip_rest::estate::Backend")
Implementations must verify the designated writer, authority health and commit-time protection. Readback and readiness include peer convergence.

[JournalStore](trait.JournalStore.md "trait tcl_bigip_rest::estate::JournalStore")
A session in durable, access-controlled storage holding exclusive coordination rights for the plan and all its affected authorities.

[ReadSource](trait.ReadSource.md "trait tcl_bigip_rest::estate::ReadSource")
An observation source for estate previews, independent of mutation.
