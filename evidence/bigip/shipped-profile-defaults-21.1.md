# Shipped profile defaults and the SCF importer on BIG-IP 21.1

Measured on 7 December 2026. Answers
[which shipped profile defaults the SCF importer reproduces on BIG-IP 21.1](questions/21-1-shipped-profile-defaults.md).
For the file set and load order, see [shipped base objects](shipped-base-objects-21.1.md).

## Assumptions

- **Release.** BIG-IP 21.1.0.1 build 0.0.26. The input is `profile_base.conf` from the owner's private ISO
  extraction. The effective values come from the BIG-IP VE lab guest on `tank`, which runs the same version and
  build with LTM, APM and ASM provisioned. Only `tmsh list` was run on it.
- **Importer.** `cargo xtask import-profile-defaults` on branch `bigip-21-question-answers`. The workspace requires
  rustc 1.100.1, but the default stable toolchain on the host was 1.100.0, so the importer ran as
  `cargo +1.100.1 xtask ...`.

## Which `profile_base.conf` ships

`/usr/share/defaults/profile_base.conf` (`f5base-21.1.0.1-0.0.26`, 169,356 bytes) is the file named in the loader's
`system_files_high` list. `/config/profile_base.conf` is byte-identical to it on both the ISO and the appliance, and
`rpm -qf` attributes both to `f5base`. `/config/bigpipe/profile_base.conf` (58,417 bytes) is a different file in the
older bigpipe syntax and is not on a load list.

## Root profiles

The shipped file has 131 `ltm profile` stanzas. 86 have no `defaults-from`, or `defaults-from none` (only `stats`
and `mapt`), across 73 kinds. 64 kinds have one such stanza. These 9 kinds have more than one:

| Kind | Stanzas without a parent | Parent listed by `tmsh list ltm profile <kind> <name> defaults-from` |
|---|---|---|
| FASTL4 | `fastL4`, `security-fastL4`, `full-acceleration` | `none`, `fastL4`, `fastL4` |
| TCP | `tcp`, `s3-tcp` | `none`, `tcp` |
| HTTP | `http`, `http-transparent`, `http-explicit` | `none`, `none`, `none` |
| REWRITE | `rewrite`, `rewrite-portal`, `rewrite-uri-translation` | `none`, `rewrite`, `rewrite` |
| CLASSIFICATION | `classification`, `classification_pem`, `classification_apm_swg` | `none`, `classification`, `classification` |
| DHCPV4 / DHCPV6 | `dhcpv4`, `dhcpv4_fwd` / `dhcpv6`, `dhcpv6_fwd` | `none`, `dhcpv4` / `none`, `dhcpv6` |
| CONNECTOR | `connector`, `/Common/access-logonpage-protection-connector` | the kind has no `defaults-from` property |
| SERVICE | `service`, `/Common/access-logonpage-protection-service` | the kind has no `defaults-from` property |

The kinds `dns-acceleration`, `traffic-acceleration`, `ilx`, `analytics`, `pcp`, `nat-stats` and `map-t` returned
`Syntax Error` on this appliance, so their parents could not be checked. All other single-candidate stanzas listed
`defaults-from none`.

## Import

```sh
cargo xtask import-profile-defaults "$profile_capture" \
  --version 21.1.0.1 --output "$scratch_snapshot"
cargo xtask import-profile-defaults "$profile_capture" \
  --version 21.1.0.1 --output "$scratch_snapshot" --check
```

Both runs exited with status 1 and wrote nothing:

```text
Error: more than one root profile for fastl4
```

The importer treats every `ltm profile` without a `defaults-from` as the root of its kind. It refuses the file at
the first kind with a second such stanza. In the table above, 9 of those extra stanzas have a parent on the
appliance and 4 do not.

As a diagnostic only, the importer was run again on a private copy with those 13 stanzas removed, keeping the stanza
whose name matches its kind. Both the write and `--check` succeeded and reported
`profile-defaults: 21.1.0.1 snapshot verified`. The snapshot had 73 kinds and 355 field rows, with no field repeated
within a kind and no field parse rejected.

## Comparison with the 17.1 fixture and existing 21.1 overrides

The diagnostic snapshot was compared with the embedded table resolved at 21.1.0.1. The table has 73 kinds and 361
rows: 344 from 17.1 with no upper bound, 6 bounded to [17.1, 21.1), 6 from 21.1 and 5 from 21.0.

- The kinds and tmsh object kinds are identical: none added, none removed.
- The field names and their order are identical for every kind (355 fields).
- 348 values match byte for byte. 7 differ only in how lists and nested blocks are written, and agree once outer
  braces and whitespace are normalised:
  - Retaining braces: `HTML content-selection`, `HTTPCOMPRESSION uri-include` and `content-type-include`, and
    `WEBACCELERATION cache-uri-include` keep `{ ... }`, because the importer finds no list type in the schema for them.
  - Removing braces, keeping layout: `CLIENTSSL cert-key-chain` and `TDR filters` are stripped of their outer braces
    but keep their original line breaks.
  - Keeping braces and layout: `HTTP enforcement` keeps both.
- The 21.1 bands for `CLIENTSSL` and `SERVERSSL` agree with the shipped file: `options`
  (`dont-insert-empty-fragments no-tlsv1.1 no-tlsv1 no-ssl`, the same token order), `cipher-group`
  (`/Common/f5-default`) and `ciphers` (`none`). So do the 21.0 bands for `JSON` and `SSE`.

## Public lookups, shipped values and effective values

Public lookups used `profile_field_default(type, field, Some(21.1.0.1))` from a scratch crate. The effective values
are from `tmsh -q list ltm profile ...`.

| Case | Public lookup | Shipped `profile_base.conf` | Effective `tmsh list` |
|---|---|---|---|
| Scalar: `tcp idle-timeout` | `300` | `300` | `300` |
| List, versioned override: `clientssl options` | `dont-insert-empty-fragments no-tlsv1.1 no-tlsv1 no-ssl` | same order | `{ dont-insert-empty-fragments no-ssl no-tlsv1.1 no-tlsv1 }` |
| Reference: `clientssl cipher-group` | `/Common/f5-default` | `/Common/f5-default` | `f5-default` |
| List: `http-compression content-type-include` | `text/ "application/(xml\|x-javascript)"` | `{ text/ "application/(xml\|x-javascript)" }` | `{ text/ "application/(xml\|x-javascript)" }` |
| Inherited: `s3-tcp idle-timeout` (no explicit parent) | none for `s3-tcp`; `tcp` gives `300` | not set on `s3-tcp` | `300` |
| Set on the derived profile: `s3-tcp proxy-buffer-high` | `tcp` gives `65535` | `262144` | `262144` |
| Absent from the shipped root: `tcp hardware-syn-cookie` | `None` | not present | `enabled` |
| Unknown field: `tcp no-such-field` | `None` | not present | not applicable |

On the `tcp` root, all 59 fields in the shipped file match the effective listing. The effective listing has 24 more
properties than the shipped stanza, among them `hardware-syn-cookie`, `ip-ttl-v4`, the `mptcp-*` fields,
`defaults-from`, `partition` and `app-service`. A public lookup returns `None` both for these fields and for a field
that does not exist.

## SCF export

One SCF was exported with `tmsh save sys config file bnc8_scf no-passphrase`. The command, the files it produced and
their deletion are recorded under [SCF export](shipped-base-objects-21.1.md#scf-export).

None of the 131 shipped `ltm profile` stanzas is in the SCF:

- The 73 stanzas named after their kind (`tcp`, `fastL4`, `http`, `clientssl`, `serverssl`, ...).
- The 4 extra roots (`http-transparent`, `http-explicit`, `access-logonpage-protection-connector` and
  `access-logonpage-protection-service`).
- The 9 children with an implicit parent, such as `s3-tcp` and `full-acceleration`.
- The 45 profiles with an explicit `defaults-from`, such as `clientssl-legacy` and `f5-tcp-progressive`.

No shipped profile field is written. The SCF's 10 `ltm profile` stanzas are user profiles: 8 `client-ssl` and
2 `server-ssl`, each with `defaults-from /Common/clientssl` or `/Common/serverssl`. They do not write every inherited
field. A minimal stanza writes `app-service none`, `cert-key-chain`, `defaults-from`, `inherit-ca-certkeychain` and
`inherit-certkeychain`. Some write a field whose value equals the parent's shipped value: for example,
`authenticate-depth 9` and `peer-cert-mode ignore` on `__tcl_lsp_evtflow_efd_clientssl_dynamic`. This export does not
show whether such a field is written because a user set it, rather than because it differs from the parent.
