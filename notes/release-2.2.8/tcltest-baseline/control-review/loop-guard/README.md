# Loop condition guards inside tcltest scripts

All four cases pass in all five pinned interpreters, Tcl 8.4.20,
8.5.19, 8.6.18, 9.0.5 and 9.1.0. An existence check guards the
imported and qualified positive reads. The loop under a negated
check reaches the missing read, and the unset in the last case
removes the binding before that read.

The fresh settled Tcl 8.6 LSP probe on `19a036f` reports W210 on both
positive reads as well as both negative controls. The variable spans
are recorded in the raw probe. The projected loop had evaluated its
condition without applying its true edge to the body.

[Fixture](loop-guard.test) · [Fresh settled regression](red.json)
