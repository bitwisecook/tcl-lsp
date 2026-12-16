# #2999 current format baseline

The [42 transcripts](baseline.jsonl) cover both freshly built Rust products at `32922c361806df1cb37cd803d4726a3040ca3a06` against Tcl 8.4.20, 8.5.19, 8.6.18, 9.0.4, 9.0.5, 9.1b0 and 9.1.0. All runs used `LC_ALL=C.UTF-8`.

- C35 both runtimes accept `%b` and `% b` on 8.4 and 8.5, where native Tcl reports a bad field specifier. Both accept `%#.30llb` on 8.5, where native Tcl rejects `b`. Ordinary decimal and hexadecimal controls agree. All three binary specifiers agree from 8.6 onward. [Format controls](format-specifiers.tcl)
- C156 both runtimes emit IEEE infinity at the halfway boundary on every release. Pinned Tcl keeps the exact tie at signed `FLT_MAX`, including Tcl 9. Tcl 8.4–8.6 also clamp larger magnitudes. Native Tcl 9 emits signed infinity above the tie. [Float controls](../../2933/repros/c156-float-pack.tcl)
- The uncounted double field still treats its argument as a list in both product builds on every release. Native Tcl reads one scalar floating-point argument and reserves list reading for the explicitly counted `d2` field. [Scalar and counted controls](../binary-scalar-field.tcl)

The follow-up should keep the format grammar in `tcl-syntax::format`, thread the selected release and S1 conversion through the shared binary packer, and preserve the existing typed-operand reads. Both runtime adapters already call the shared packer.
