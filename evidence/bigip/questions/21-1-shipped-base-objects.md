# Which base objects and selected field defaults ship with BIG-IP 21.1?

- **Status:** open
- **Asked by:** [name-handling plan](../../../docs/work/name-handling/plan.md#big-ip-and-irules-questions), items 118b and 119, following Q2 and Q3.
- **Waiting on it:** The base-object reader in `rust/tcl-bigip-schema/src/base_objects/mod.rs` and the SCF fallback used by `tcl-bigip` and the report query engine.
- **Releases wanted:** BIG-IP 21.1 only. Record the exact four-component version and build on the owner's capture. The embedded 17.1 data is the historical comparison fixture.

## Why it is asked

SCF exports omit shipped objects that the loader supplies. The fallback uses a
17.1 snapshot with 7,669 identities and 1,780 objects carrying selected fields.
The 21.1 observations identify two shipped files and check two SSL profile
fields. They establish neither the complete shipped-file set nor this inventory.
[Existing 21.1 observations](../tmsh-21.1-name-handling.md#shipped-and-effective-defaults)

## What is needed

- The exact appliance version and build, platform and relevant module set,
  with the shipped-file manifest and file precedence confirmed for that capture.
- An inventory of `(module, object type, qualified name)` and the selected
  per-object fields omitted from SCF. Record identities separately from fields,
  and account for duplicates, replacements, and entries whose coverage is unknown.
- Add, remove and field-change counts against the historical fixture, plus a
  minimal public example that resolves a shipped object in an SCF and uses the
  actual supplied object when the archive includes it.

## Procedure

Use the owner's local capture and shipped-file manifest in the separate
session that has access to them. Confirm file provenance and ordering from
that capture. Build a deterministic projection in private scratch and replay
it to check the same inventory and field results. The answering agent hands
back build-stamped counts, minimal observations, and missing or conflicting
coverage. Keep the capture, manifest and bulk extracted tables private.

## Answers

| Date | Release | Context | Result | Evidence |
|---|---|---|---|---|

## What the answers mean

A complete result supplies the 21.1 inputs and acceptance examples for a
reproducible base-object extractor. Coverage is specific to the recorded build
and module set. The existing 17.1 comparison remains available.

## Still open

The exact manifest and full 21.1 inventory await access to the owner's capture.
