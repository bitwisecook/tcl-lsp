# TclVM usage wording through aliases

The steward's Q10.11 decision tracks arity wording after the RC for direct aliases with no fixed words, ordinary user-ensemble forwarding, and the same alias when mapped through built-in `dict`. The first two routes reproduce on plain `rust` `294af8a9d`. The ability to map the built-in dict exposes the same TclVM wording difference on the C241 candidate. The C241 portion retains working mapped set/get, correct result codes and error codes, restoration of the shipped map, and the reviewed fixed-prefix alias behavior.

The pinned ordinary control compares the caller's direct alias name and its ordinary ensemble prefix. TclVM uses the target's usage. The built-in mapped control verifies both a successful set/get and removal of the replacement member upon map restore. Standalone matches all native rows, including the mapped name in the usage text. TclVM reports the qualified implementation name for the two missing-argument calls. It agrees on error status and error codes and on all functional rows. [Mainline and candidate receipts](../../3040/README.md#fixed-arguments-from-mapped-aliases)

Normal TclVM aliases rebuild a Tcl script to preserve command-level parsing and control semantics. When changing invocation provenance, retain those semantics and the shared alias lookup, lifecycle and trace behavior. Run the ordinary and mapped controls against the matching ancestor and the actual merge.

[Current-mainline ordinary control and result](../../3040/review/alias-prefix/ordinary-empty-alias-mainline.json) · [C241 mapped zero-fixed control](../../3040/review/alias-prefix/dict-mapped-zero-fixed-control.tcl) · [Exact C241 candidate result](../../3040/review/alias-prefix/dict-mapped-zero-fixed-b2f5d83fa.json)
