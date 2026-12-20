# Chunk 11 VM rows

The fresh TclVM baseline on `fdeecbe762a4981629f829de5ce46744e757602c` was compared with the five pinned Tcl shells. C172 already matches. The VM refuses the compiled `array for` on the three Tcl 8 releases and exposes both `::tcl::array::for` and `::tcl::string::insert` only on Tcl 9.0 and 9.1. The narrow pre-existing C24 fix and command-gate owner cover that result.

C181 still differs in compiled local enumeration. C185 already rejects the ambiguous prefix but the Tcl 9 diagnostic lacks the supported `default` member. C184’s five search and statistics members are present from #3026. The remaining cases are the `default` member, legacy private array member visibility and qualified invocation arity where it needs C241.

The branch `codex/2.2.8-11-2545` is limited to C181, C184, C185 and C172. The C25 assembler work stays with chunk 13.
