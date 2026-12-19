# Validation: #3128 (#3109), merged as cbc8620c, compared with base 45001a83

Validator: Opus. The steward hand-verified L2 over the LSP.

**Verdict: PASS.** Final-review F1 and F2 are fixed. Merged has no correctness regression, no panic, and no case where base gave the right answer and merged does not.

## Fixtures
- 39 old repros were re-run, and 48 new fixtures (42 single-file, 6 two-file) were checked against tclsh 8.4–9.1.
- Improvements include glob imports, `namespace origin`, and calls made before a source rename, a `forget` or a redefinition.

## Corpus
- CLI corpus: 141 tcllib files, 0 differences.
- LSP corpus: 288 probes. 12 differ, and each one only adds the `namespace import` argument to references, which is intended.

## Low-severity inconsistencies
L2 (verified by hand), L3 and L4 were added to the follow-up #3196:
- **L2:** the alias caller is dropped from the references of a qualified call.
- **L3:** for TclOO imports, the import argument is dropped from references.
- **L4:** the declaration is missing from the references of an earlier call.

## Older gaps equal to base
- A cross-file rename or delete after an import.
- A plain `rename ::a::p {}` followed by `a::p` still resolves.
- `-force` over a local proc.

## Performance
References from a proc definition scale with the number of importing namespaces: about 3.3 s at N=100 and 18 s at N=300.
