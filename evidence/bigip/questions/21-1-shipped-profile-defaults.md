# Which shipped profile defaults does the SCF importer reproduce on BIG-IP 21.1?

- **Status:** answered on 21.1 for VE; two kinds need the `tam` module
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
| 2026-12-07 | 21.1.0.1 build 0.0.26 | `cargo xtask import-profile-defaults` and `--check` on the shipped `/usr/share/defaults/profile_base.conf` (`f5base`; `/config/profile_base.conf` is identical; the bigpipe copy is a different, older-syntax file), and read-only `tmsh list` on the lab unit | Both runs refused with `more than one root profile for fastl4`. 86 parentless stanzas cover 73 kinds, 9 of them with more than one. On the unit, 9 of the extra stanzas inherit from the kind's root and 4 are true roots (`http-transparent`, `http-explicit` and two `access-logonpage-protection` objects). With those 13 removed in a private diagnostic copy, the write and `--check` passed: 73 kinds and 355 fields, the same kinds and field order as the 17.1 fixture. 348 values match, and 7 differ only in braces or line breaks around lists and nested blocks. The 21.1 SSL `options`, `ciphers` and `cipher-group` bands and the 21.0 `JSON` and `SSE` bands match the shipped file. | [Shipped profile defaults](../shipped-profile-defaults-21.1.md) |
| 2026-12-07 | 21.1.0.1 build 0.0.26 | One owner-approved SCF export, `tmsh save sys config file bnc8_scf no-passphrase`, whose files were deleted afterwards | None of the 131 shipped `ltm profile` stanzas is in the SCF: not the 73 kind roots, the 4 extra roots, the 9 implicitly derived profiles such as `s3-tcp`, or the 45 profiles with an explicit parent. No shipped profile field is written. The 10 SCF profiles are user `client-ssl` and `server-ssl` profiles with `defaults-from /Common/clientssl` or `/Common/serverssl`. They write a subset of fields, some equal to the parent's shipped value (`authenticate-depth 9`). | [Shipped profile defaults: SCF export](../shipped-profile-defaults-21.1.md#scf-export) |
| 2026-12-07 | 21.1.0.1 build 0.0.26 | `cargo xtask import-profile-defaults` and `--check` on the unmodified shipped `/usr/share/defaults/profile_base.conf`, after the owner chose the root rule (2026-12-07: a kind's root is its parentless stanza named after the kind; other parentless stanzas of that kind are skipped) and `rust/xtask/src/import_profile_defaults.rs` was changed to apply it | Both runs passed. The snapshot is byte-identical to the earlier private diagnostic snapshot built from the copy with the 13 stanzas removed (73 kinds, 355 fields). The importer still refuses a kind whose parentless stanzas include none, or more than one, named after the kind (unit tests `root_is_the_parentless_stanza_named_after_its_kind`, `several_parentless_stanzas_without_a_kind_name_are_refused`). | [Shipped profile defaults](../shipped-profile-defaults-21.1.md) |
| 2026-12-24 | 21.1.0.4 build 0.0.3 | VE, two module sets | 797 shipped fields of 119 profiles equal the effective values, and none is contradicted. `ilx`, `map-t`, `nat-stats` and `pcp` agree too; `analytics` can be listed with AVR | [Profile defaults](../lab3-2026-12-24/README.md#profile-defaults) |

## What the answers mean

The SSL observations support the two existing override fields for that build.
The full import and public lookup comparison establish wider profile coverage.

The importer cannot read the shipped 21.1 file as written. In `profile_base.conf`,
a profile with no `defaults-from` is not always a root: `s3-tcp`,
`full-acceleration` and others inherit from the profile of their own kind. The
same file also has true roots besides the kind's own profile. A rule that matches
the appliance takes, for each kind, the stanza named after the kind (`fastL4`,
`tcp`, `http` and so on). With that rule, the 21.1 values agree with the
existing table and its 21.0 and 21.1 bands. Only the lexical form of 7 list and
nested-block values differs: the importer's output keeps braces and line breaks
where the 17.1 table flattened or removed them. A table regenerated from 21.1
would change those lookups unless list values are normalised in the same way.

Public lookups are keyed by kind. A derived profile such as `s3-tcp` inherits
through its kind's root, and its own shipped fields (`proxy-buffer-high 262144`)
cannot be looked up. On the `tcp` root, 24 effective properties are absent from
the shipped file, `hardware-syn-cookie enabled` among them. For these the lookup
returns `None`, as it does for an unknown field, so a missing shipped field and
an unknown field look the same.

The SCF export confirms that every shipped profile, and every field on it,
comes only from the base file. An SCF reader must take all shipped profile
values, including those of derived shipped profiles such as `s3-tcp`, from a
shipped-defaults table. A user profile's SCF stanza does not list every
inherited field, so its effective values come from its own fields, then its
parent chain, then the shipped root. Whether the SCF leaves out a field because
it equals the parent, or because it was never set, is not shown. A written field
can equal the parent's value.

**Owner decision (2026-12-07).** A kind's root is its parentless stanza named after the kind (compared without case or
punctuation, so `fastL4` is the `fastl4` root and `clientssl` the `client-ssl` root); the other parentless stanzas of
that kind (`s3-tcp`, `security-fastL4`, `http-transparent`, …) are not roots. This is what the appliance shows. The
importer applies it, and the unmodified shipped 21.1 file now imports and checks.

## Still open

- Effective parents and values for the 7 profile kinds that cannot be listed
  without their modules (`dns-acceleration`, `traffic-acceleration`, `ilx`,
  `analytics`, `pcp`, `nat-stats` and `map-t`).
- Effective values for fields in kinds other than `tcp`, `client-ssl` and
  `http-compression`, and for the derived profiles that the table does not hold.

**24 December 2026:** answered in [Profile defaults](../lab3-2026-12-24/README.md#profile-defaults), except the effective values of `dns-acceleration` and `traffic-acceleration`. They need a module (`tam`) that a VE does not have.
