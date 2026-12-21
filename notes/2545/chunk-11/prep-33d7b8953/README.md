# #3218 indexed write through a promoted element alias

A00.76 clears this narrow merge correction. The local `33d7b89533a5b5a30e1992d92c92421e0f341018` checkpoint builds on the [integration and fail-first receipt](../prep-5594cccae/README.md). TclVM retains the existing rejection when an undefined element alias is used as an array, and permits a write once `array default set` has created an array at that cell. The existing array-write implementation authors both outcomes. [Correction and test fixture](indexed-alias.diff)

All four VM parity harness tests pass. The complete Tcl 9 storage fixture and standalone indexed-alias witness each match all eight TclVM file and stdin comparisons on Tcl 9.0.4, 9.0.5, 9.1b0 and 9.1.0. All sixteen inherited TclVM linked-cell rows match. The TclVM arity witness repeats the separate qualified and compiled array usage differences, with the C241 dict controls verified on the preceding preparation. [VM parity](vm-parity.txt) · [Storage](storage.json) · [Indexed alias](element-alias-indexed-write.json) · [Linked cells](linked-cells.json) · [Array arity](c241-array-arity.json)

#3218 awaits the actual #3216 merge, replay and independent verification before its eligible sync and publication.
