# #3011 standalone precision and foreach baseline

The existing `rust/tcl-vm/tests/data/tclsh_parity/double_string_reread_precision.tcl` fixture ran in both fresh products built from `32922c361806df1cb37cd803d4726a3040ca3a06`. The native references were Tcl 8.4.20, 8.5.19, 8.6.18, 9.0.4, 9.0.5, 9.1b0 and 9.1.0, using `LC_ALL=C.UTF-8`. The [14 transcripts](baseline.jsonl) match in TclVM and in both products on Tcl 9.

C144 on standalone Tcl 8.4, setting `tcl_precision` to 17 still prints a 12-digit value. On 8.5 and 8.6, setting the precision to 12 leaves the default short representation instead of printing 12 digits. Reuse the existing release-specific double print and read-back model when wiring the interpreter variable to string generation.

C145 standalone `foreach` still retains the exact 8.4 double, so multiplying it by three compares equal to one. Tcl 8.4 reads the value back through its list spelling and the comparison is false. Use the existing list conversion owner in standalone `cmd_control.rs`. The fixture covers the other double-to-string reads under an explicit precision as controls.
