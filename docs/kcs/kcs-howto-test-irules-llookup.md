# KCS: How do I test `llookup` in an iRule?

> **Audience:** User
> **Type:** How-To

## Applies to

iRule Event Orchestrator in-process runner

## Question

How do I build a multimap and check what `llookup` returns?

## Before you start

Run the test in the in-process iRule runner.

## Answer

1. Build each key-value pair with `list`, then build the multimap with
   another `list` call.

   ```tcl
   set mmap [list [list key {two words}]]
   set result [llookup $mmap key]
   ```

2. Check the result as a value. For one match, `$result` is `two words`.
   With multiple matches, the result is a list in input order.
3. To test rejection, add a pair with three elements. Expect an empty
   result even if the malformed pair follows a matching pair.

## How to tell it worked

The single-match result has the string form `two words`. An absent key
or a malformed multimap returns an empty string.

## Related

- [KCS index](README.md)
- [Glossary](../GLOSSARY.md#irules-multimap)
- [iRule test framework](../design/contracts/irule-test-framework.md)
