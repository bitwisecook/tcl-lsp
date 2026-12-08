# Native shim verification for #2353 and #2355

Both issues reference C Tcl 9.0.4 and are closed as completed with bug and wasm-runtime labels. #2353 closed on 15 October after PR #2463 merged to rust at 1064f17bc. #2355 closed with the PR #2465 merge at 1890e99cf. A revision-matched shim execution remains part of this audit.

Independent direct C ABI probes compiled against the provisioned Tcl 9.0.4 and Tcl 9.0.5 libraries. Both exited zero and emitted identical stdout and empty stderr. They confirm integer status, result and errorCode, malformed UTF decoding and modified NUL controls. The current shim's real C extension fixture covers the reported integer endpoints, both legal signed/unsigned boundaries, and compares result and errors byte for byte. The direct C oracle also checks an interior negative and the value immediately above UINT_MAX. The shared UTF case set and exported extern-C wrapper tests cover all of the reported explicit byte sequences.

Run the evidence script with the exact revision, a private build target, and a new receipt directory. The two native test executables test the statically linked C extension and exported shim wrappers. This evidence does not use an external dynamically linked consumer. No Cargo run has been performed for this checkpoint yet.
