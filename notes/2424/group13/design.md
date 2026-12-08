# #2424 — owner analysis (group 13, read-only code map; nothing run)

- O103 (both forms, optimiser/propagation.rs `try_o103_proc_fold`, `try_fold_static_proc_call`) and the
  value lattice (`TransferModule::proves_call`) trust a module proc only through `cfg.calls_procedure`,
  filled from `ModuleCommandBindings::exact_procedure_call`: one exact `MayBinding::Target` with
  `retained_definition`.
- That Target is created only in the Define/Procedure arm of `apply_may_binding_transition`
  (tcl-compiler/src/command_binding.rs), which installs it unconditionally (`bindings.replace`),
  without asking whether the holder namespace exists.
- No compiler fact answers "does namespace X exist here". Registry facts exist but are dropped:
  `NamespaceTransition::Ensure` (namespace eval, rename to a qualified target) is ignored by the binding
  walk. `package require` already makes the whole binding domain opaque (no O103 at all).
- Owner fix: a must-exist namespace set on `ModuleCommandBindings` (seed `::` + holders of
  profile-visible non-package registry commands; Ensure adds namespace + ancestors, qualified against the
  exact current namespace; Delete removes the subtree; joins intersect). In the Define arm, a
  definition whose holder is not must-exist joins the prior binding (may-defined) instead of replacing it.
- Controls: `namespace eval ip {}` first → exact; `namespace eval ::ip {proc version …}` → Ensure seen
  before the body walk → exact; creation inside `if` → intersection → may-defined; `::tcl::mathfunc::f`
  → registry seed on 8.5+.
- Observability: the top-level repro aborts at the `proc` under `tclsh file`; the stdin command loop
  (before-stdin-oracle.txt) continues past the error and shows the divergence.
