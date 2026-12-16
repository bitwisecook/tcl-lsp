# Integrated C3 candidate replay

Both local gates pass on `d2207609f1011574695a832d1c8728c7aa85f304`, including 30 smoke tests. Fresh CLI and settled LSP agree on the 38 Tcl 8.6 and 9.0 comparisons from the earlier candidate, with zero suppressed W210. This includes safe and reverse read order, by-name getters, other frames, rebound commands, execution traces and variable-write traces. The two inherited computed-dispatch silent controls remain recorded in the matrix. [Result table](results.tsv) · [Product provenance](provenance.json) · [Local gates](rust-check.log)
