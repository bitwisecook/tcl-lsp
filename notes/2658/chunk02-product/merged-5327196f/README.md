# Clean merged same-command alias replay on 5327196f

Fresh CLI and language server binaries were built in an empty Cargo target at commit 5327196fdf65041ec4f7412d7c5d19f3bf657ba9. All 38 fresh CLI and settled LSP pairs match across Tcl 8.6 and 9.0, with zero suppressed W210. The 75 native baseline and 20 computed-trace cases agree across the five pinned Tcl releases.

The original same-frame alias write makes the following read safe. The early-read, different-frame, rebound-command and trace controls preserve their diagnostics. Two opaque computed-setter controls retain their baseline silence.
