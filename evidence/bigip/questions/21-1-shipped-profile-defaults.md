# Which shipped profile defaults does the SCF importer reproduce on BIG-IP 21.1?

- **Status:** partly answered
- **Asked by:** [name-handling plan](../../../docs/work/name-handling/plan.md#big-ip-and-irules-questions), items 118b and 119, following Q2 and Q3.
- **Waiting on it:** `rust/xtask/src/import_profile_defaults.rs`, `rust/tcl-bigip-schema/src/profile_defaults/mod.rs` and the public effective-default and report queries.
- **Releases wanted:** BIG-IP 21.1 only, pinned to the exact version and build of the owner's capture.

## Why it is asked

The Rust importer has passed against a scratch export. The existing appliance
evidence covers the `options` fields of the root client and server SSL profiles.
The complete capture is needed to verify root profile coverage, field types
and which versioned overrides the effective-default queries should use.

## What is needed

- The shipped `profile_base.conf` from the manifest, with package provenance,
  exact version and build, plus the root profile count by kind.
- A repeatable import that preserves authored lexemes, parses schema list
  fields consistently, and accounts for derived profiles and omitted fields.
  Record any ambiguous, rejected or missing rows.
- Compare against the historical 17.1 profile fixture and existing 21.1
  overrides. Record shipped and effective TMSH values independently when a
  comparison is available. Preserve the distinction between missing and unknown.

## Procedure

Use private paths and the measured four-component version in the command
below. Run it once to write a private scratch snapshot, then repeat it with
`--check` and the same output. Compare the public lookups for representative
scalar, list, inherited, and absent fields. Keep the source capture and bulk
output private, and return build-stamped counts and minimal observations.

```sh
cargo xtask import-profile-defaults "$profile_capture" \
  --version "$release" --output "$scratch_snapshot"
cargo xtask import-profile-defaults "$profile_capture" \
  --version "$release" --output "$scratch_snapshot" --check
```

## Answers

| Date | Release | Context | Result | Evidence |
|---|---|---|---|---|
| 2026-11-23 | 21.1.0.1 build 0.0.26 | Shipped root client and server SSL profiles, and effective TMSH listing | Both `options` fields contained the four flags in the current 21.1 override. The effective listing ordered them differently. | [Shipped and effective defaults](../tmsh-21.1-name-handling.md#shipped-and-effective-defaults) |

## What the answers mean

The SSL observations support the two existing override fields for that build.
The full import and public lookup comparison establish wider profile coverage.

## Still open

Full 21.1 import and byte check using the owner's local capture, and a record
of remaining field or profile differences.
