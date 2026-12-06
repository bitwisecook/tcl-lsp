# Item 291 — VM registry dependencies

[Plan](../../plan.md) · [Design](../../../../design/build-time/291-vm.md)

The VM's namespace dispatcher uses its current command-availability store
and query. An embedding host's explicit command-surface override still
supplies the broader host command vocabulary. A missing namespace spec
produces a host refusal.

The authored timer simulator uses the existing installed iRules event rows
through the registry's timer-context query. An absent surface supplies no
frame evidence, even for `RULE_INIT`. An installed iRules surface retains
the initialisation and connection frames and leaves unknown event names
unclassified. Hosts install the same surfaces and explicitly enable the
simulator as before.

VM harness constructors use the public core constructor and are available
without the dev feature. The VM and engine integration crates retain the
feature for closed native conformance. Registry-owned command selection and
BIG-IP execution context remain at their existing owners. D31 remains open.

## Verification

- `cargo tree --locked -p tcl-vm -e normal` lists `tcl-native-model` and
  excludes `tcl-dialect-*`, `tcl-lib-*` and `tcl-catalogue*`.
- The source scan finds no direct imports of registry `native_*`,
  `commands`, `events` or `default_registry`, including grouped imports.
- The item 259 [registry-spec edit](../../../build-test-cost/current-state.md#item-291-vm-registry-spec-rebuild)
  rebuilt one iRules library test unit and zero VM units.
- `make check-host-lockfiles` passed.
- The namespace conformance filter passed all seven tests with Tcl 8.4.20,
  8.5.19, 8.6.18, 9.0.4 and 9.1.0, and Jim 0.84-15-g2f8e155, selected.
  The broader namespace suite had 135 passes and three failures already
  named in the [17 November inventory](../../lists/execution-failing-2026-11-17.txt).
- All eight retained-activation, ten authored-static, and four host
  activation and native-source tests passed.
- Strict Clippy passed for the registry and VM libraries. Workspace-wide
  gates and comparisons are part of the end-of-stage pass.
- The feature-free simulator integration binary built. Its surface-installing
  control passed. All three live loader and timer cases still refuse
  `StringAccess(Unavailable(ProtocolUnavailable))` as recorded in
  [item 650 in the plan](../../plan.md). The public VM timer and static tests
  exercise the timer boundary with their retained activations.
