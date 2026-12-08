# Review of semantic tokens for scoped imports

Sol verified that the existing semantic-token test-first patch still applies at `210dfb2a6`. The ordered shared realm walk is the right place to consume typed registry import and forget transitions. The Tcltest command option and body roles already belong to the registry.

Test relative qualification and reopening an identical namespace, including explicit `namespace eval ::` against root identity. Preserve proc declarations that occur before the first import. The registry transition currently loses the force flag, so retain conservative behavior unless the registry exposes it. An import-free document and an exact-only document should avoid a full registry enumeration. Reopened and sibling bodies should share wildcard enumeration, with a benchmark for fresh semantic tokens and edit refresh. P61 tracks this cost.

The indexed substitution completion path from PR #2770 also runs for Tcl, and declines documents with namespace imports. Ordinary option completion looks up the written head. Independently compare `-bo` completion for the qualified tcltest command and the bare scoped import with before, after-forget and sibling controls. The reporter's product checks are semantic tokens. This review ran no tests.
