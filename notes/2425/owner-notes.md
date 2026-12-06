# #2425 quoted substitution ends

Based on 56471ee98. The frozen logs in /tmp/tcl-agent-runtime/2236-2425 show the exact Tcl 8.6 and 9.0 repro printing x3y before optimisation and x1b}]y after it. Their two whole-word controls hold at outputs 0 and 3. Fresh tcl-probe-checked 5d64999c9 repeats this in red-product.jsonl and also makes the nested quoted argument syntactically invalid.

The shared lexer exposes the offset after a complete command substitution. O129 asks for that boundary only when the existing interpolation walk reaches an opening bracket and advances directly to the returned end. The same boundary answers O100's whole-word test. O129 lets the whole-word route own a substitution occupying the entire word, and keeps the existing escape and quoted-word rewrite-span guards. The patch removes both raw bracket-depth counters.

The product regression pairs two Tcl dialects with their pinned C Tcl interpreters. It covers braces hiding either bracket, quotes hiding a closing bracket, an escaped delimiter, multiple substitutions in one word, the reported whole-word controls, a whole-word fold that still applies, and literal text in a braced word.

Patches pass rustfmt, git diff --check and candidate reverse-application checks. The expanded fixture is red on the frozen CLI. The candidate itself has not been built or executed.
