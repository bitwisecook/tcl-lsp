# Alias trace observation outside the command-binding lattice

On `b00c90bd`, the observer test passed for direct, nested, prefixed
and computed trace registrations. The test also compares the binding
states of a trace query and a trace registration. Their binding states
compare equal while their trace observations differ. All 27 focused
caller-frame tests passed on the same revision.

The observer consumes the already resolved invocation and follows the
existing readable-body replays. CFG preparation uses the result before
producing a literal caller-name summary. The ordinary binding lattice,
its equality and its fixpoint use the same facts as before.

[Trace observer test](chunk02-2960-b00c90b-trace-owner.log) ·
[Caller-frame tests](chunk02-2960-b00c90b-caller-frame.log)
