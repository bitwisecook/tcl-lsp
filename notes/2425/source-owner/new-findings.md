## Interpolation boundaries

An archived `tcl opt --profile full` was replayed on fixed inputs under Tcl 8.6.18 and 9.0.5. The original lets a bare word contain a literal quote, keeps two adjacent command substitutions in one word, keeps a dollar literal before an independent substitution, and keeps the backslash escape boundary before an empty substitution. The original processes exit zero and write no stderr. After optimisation the first three error and the last prints a different byte. The exact transcripts are in this directory.

The `info patchlevel` witness for a command-looking variable name also runs under the report's Tcl 9.0.4. The returned version is the expected output. All versions reject the archived rewrite.

The lexical owner already retains written `WordExpr` parts and their provenance. Use those spans for the enclosing word and genuine command substitutions. A word-ending `]` can be present or just beyond the recorded outer extent, depending on its last token. Verify the complete lexical spelling before editing. Preserve a separator if removal would extend a preceding variable name or escape, and decline bare quote conversions when the literal would terminate the new quote. Replay the old test first, then exact programs and safe folds through all pinned releases.
