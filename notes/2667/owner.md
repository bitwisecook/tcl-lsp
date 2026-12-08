# Tcl 8.4 bare variable extent

Pinned Tcl 8.4.20 reads the low eight bits of the decoded legacy code unit when checking whether a character can continue a bare variable name. Tcl 8.5.19 and later use the separate ASCII bare-name rule. The checked Arabic example prints `prefixتغير` under 8.4.20, while the old compact output errors for missing `م`. Both the direct word and `subst` forms were checked on 8.4.20 and 8.5.19.

The proposed owner is the shared name scanner, with release policy from Tcl dialect and a bounded three-byte decode on non-ASCII 8.4 input. The lexer, direct runtime word decomposition, array index handling and minifier braces use that rule. The draft keeps the existing F5 profile policy explicit. Separate expression, code generation and recovery defaults still need an audit. Apply both test-first patches before the owner patch, and check formatter and compact differential output under the five pinned Tcl releases. The drafts apply off tree and have not run Cargo.
