# #3000 representation baseline

The [14 fresh product runs](baseline.jsonl) cover both Rust runtimes on clean `rust` at `32922c361806df1cb37cd803d4726a3040ca3a06`. The [fixture](representation.tcl) ran against Tcl 8.4.20, 8.5.19, 8.6.18, 9.0.4, 9.0.5, 9.1b0 and 9.1.0, using `LC_ALL=C.UTF-8`. The representation witness reads only the type and the presence of a string representation. All processes exited successfully.

- C36 remains visible in TclVM. The compiled expression and multiword `string cat` return correct values, with a pure string where C Tcl exposes an int or string type.
- C56 search results agree. TclVM's operands start as strings. Standalone preserves the bytearray type, with an existing string representation where pinned Tcl 9 has a pure bytearray before and after the search.
- C57 results and bad-index messages agree. Tcl 8.6 converts a canonical list to a string even with no bound. Tcl 9 preserves the list with no bound, and converts it with an explicit valid or invalid bound. Both products retain a list in the observed cases.
- C66 replacement bytes agree. Tcl 9 leaves both operands as pure bytearrays and produces a pure bytearray. Both product results have a pure string representation.
- C67 the warmed ASCII list control preserves its list and the observable result agrees in both products. A wider control for the precise original length-cache path remains.
- C165 a character read changes the computed minimum wide integer to its `-8` spelling on Tcl 8.4/8.5. TclVM reproduces the difference on 8.4. Standalone keeps the integer through both character reads on 8.4/8.5.

The next implementation step is to extend the existing value adapters with the type transitions the shared string commands need. Preserve the command results and the C67 controls above. Coordinate use of `tcl-cmd-core::string` and the S2 character owner through the board before changing either.
