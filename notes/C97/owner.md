# Script filename state

All five pinned Tcl releases agree on the expanded file and stdin fixtures. The main filename is visible in procedures. A setter inside a sourced file replaces the innermost script's name until return. Source return and error restore the previous value. A setter on stdin persists across commands. The two-operand form errors and leaves the value unchanged. The fresh native product has the existing file and setter gaps on all five profiles. Its sourced file path is visible before the setter.

Move ownership of the path push and pop down from command dispatch to the native VM's common file evaluation boundary, which already handles both entry methods. This preserves the current one push for every normal source and covers host eval_file callers as well as CLI files. Use the existing stack and release/arity data. A setter updates its top value, or installs a value when no file is active, as the standalone interpreter already does. Keep raw path handling on the interpreter-specific path boundary. The real file path continues to own error frames even when the script name is overridden. No registry changes or second parse appear necessary.

Verify the same case with explicit entry and source paths, procedure calls, multiple sequential stdin commands and nested errors. Add the CLI coverage to the existing top-level suite.

Luna found that a Rust Unicode projection loses isolated surrogate U+D800. Tcl 8.4.20 through 9.1.0 all preserve it through the filename setter and getter. The revised test and implementation store the path in existing TclText, retain shared string ownership, and cover the exact length and code point. The revised drafts supersede the earlier String-based drafts. No compilation has run.
