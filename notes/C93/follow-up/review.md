# Review of ordinary Tcl root substitution completion

Terra reviewed the staged patch at `210dfb2a6`. The draft reuses the analyser's existing segmented body walk and Salsa accumulator. The registry's clause plan and resolved argument roles own script-body semantics. The lexer and segmenter own delimiters and exact spans. Reuse the resolved call's body facts across the capture and walk where possible, and use the established word-closer helper for source delimiter checks.

The product test counts cold and warm analyses. Extend it with didChange on the same URI that rebinds the control or removes the substitution. Require refreshed results and a new analysis, then repeat the request and check for reuse. Keep nested controls, inert braced data and recovered word boundaries in the LSP controls. The capture guard also changes for iRules. Preserve the earlier invalidation unless a product test demonstrates the broader condition is safe. The unfinished-event reset we inspected happens before the owner walk, so we have no demonstrated corruption on that path.

The existing P55 and P59 cover traversal and retention costs. Review made no claim about test execution.

Terra staged a deterministic same-URI regression that replaces an executable body with opaque braced data around the same cursor and word bytes. It requires length before the edit, removes it after the edit, and checks one cold analysis and zero warm analyses per version. The test sets document and Salsa state directly, leaving notification wiring to the later LSP product replay. The patch applies and remains unrun.
