# Independent ordered unbind review

The fresh 9aac05c0 CLI and LSP warn at the read of x after an execution leave trace has restored the variable. All five pinned Tcl runs print the restored value and exit 0.

A strict unbind reaches the actual read of missing after an earlier write under an equivalent qualified spelling. The fresh Tcl 8.6 CLI and settled LSP miss that read. All five pinned Tcl runs report missing and exit 1. The simpler top-level qualified spelling already reports the right read and stays as a control.

Compiler regression eac1f6e9 fails first on both cases. The revised enter-trace control reads an unrelated missing variable after reaching the final strict unbind, and Tcl reports that read on all five pins.
