# TclVM per-member compiler binding for configured ensembles

This is a named post-RC follow-up under #3005. The steward approved this split from the C241 release fix under Q10.8 and A00.36.

A shipped ensemble can keep an eligible compilation for a literal subcommand after another member's mapping changes. C Tcl 8.6.18 compiles `dict for` and its unique prefix `dict fo` after `dict set` is remapped. TclVM conservatively checks the whole ensemble's shipped binding and uses normal dispatch with an additional callback error frame. The standalone runtime retains compilation when the selected live mapping leads to a registered one-word target and the source words are literal. [Pinned control and transcripts](../../3040/README.md#mapped-procedure-bodies-and-live-configuration)

Preserve deoptimisation when the selected member changes, when it comes from a substituted subcommand, or when the live binding loses its registered command identity. Carry the selected member's binding in the compiler and validate it against the live token's release, subcommand selection, prefix rules, parameters and target. Recheck restored configurations, actual replacements, traced targets, literal and substituted subcommands, and the unchanged member's exact and unique-prefix forms at all five pins.

The C241 shared regression separately checks observable changed-map dispatch. It replaces one member, invokes the replacement and verifies the other member by exact name and by unique prefix. Both products match the pinned behaviour on that control. [Functional replay](../../3040/review/live-configuration/dict-reconfigure-both-5cb8ac039.json)
