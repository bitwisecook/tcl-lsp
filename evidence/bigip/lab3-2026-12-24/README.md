# Lab answers of 24 December 2026

BIG-IP VE 21.1.0.4 build 0.0.3 on the lab guest `bigip-lab3`, `info patchlevel` 8.4.6. The first part ran with LTM, GTM, APM and ASM at `nominal`. The later part ran with LTM and GTM at `nominal`, and AFM, CGNAT, FPS, iLX, AVR and PEM at `minimum`, without APM and ASM. The unit was reserved for this work, so its configuration was changed and saved.

[`release-2.2.8/`](release-2.2.8/README.md) holds the answers for the open issues of the 2.2.8 release, with every rule that ran. [`scripts/`](scripts/) holds the scripts for the sections below; lab addresses are replaced by `192.0.2.0/24`. A name that starts with `tl228_` is a test object.

## Expressions, names and spellings in TMM and scriptd

| Question | Result |
|---|---|
| [Prefix operators](../questions/expr-other-prefix-operators-before-word-comparison.md) | `~`, unary `-` and unary `+` bind tighter than a word comparison: `PFX1` `0 1`, `0 1`, `0 -1`; `PFX2` `0 1`, `0 1`, `0 0`; `PFX3` two errors `can't use non-numeric string as operand of "+"` (`"-"`), then `0 1` ([pfx.irul](release-2.2.8/second-round/pfx.irul)) |
| [Name that starts with a byte above 0x7F](../questions/bare-variable-name-high-bytes.md) | scriptd, first hexadecimal bytes of each string by `binary scan H*`: `$متغير` gives 10 characters, `7072656669782a3a4a31`, that is `prefix` and the rest; `$é` stays text (`7b24e97d`); `subst` gives the same as `list`; `$م*3` gives `0/6`. All as 8.4.20 ([cs.tmsh](release-2.2.8/second-round/cs.tmsh)). An iRule cannot hold the name: `tmsh` refuses it with `braces are required around the expression` |
| Hexadecimal escapes | In words, list elements and `subst`, `\x` takes two digits, in TMM and in scriptd: `"a\x20b"` is `612062`. Tcl 8.4.20 takes them all (`610b`). In a regular expression `\x` takes every digit and keeps the low 16 bits: `^\x414243$` matches U+4243 ([hx.irul](release-2.2.8/second-round/hx.irul), [rx.irul](release-2.2.8/second-round/rx.irul)) |
| Integers and precision | `format %d 4294967296` is `4294967296`, `format %x -1` is `ffffffffffffffff`. `::tcl_precision` reads 12, and a write fails with `can't modify precision from a safe interpreter` ([l12.irul](release-2.2.8/second-round/l12.irul), [l13.irul](release-2.2.8/second-round/l13.irul)) |
| [Minified spelling through REST](../questions/rule-loader-minified-spelling.md) | `POST /mgmt/tm/ltm/rule` refuses `proc p {n}{return $n}` with `can't parse TCL script beginning with`. It accepts `proc p {n} {…}`, `};when`, `if {1}{…}`, `foreach a {1 2}{…}`, `while {…}{…}` and `switch a {…}`. `tmsh` accepts them all |

## Base objects

- **Load lists.** `strace` of `tmsh load sys config … verify` shows which files are opened. A full load reads `system_files_base`, then `system_files_high`, then the user files. `base` reads only `system_files_base`. `gtm-only` reads only `system_files_wide` and `bigip_gtm.conf`. The full load did not read `system_files_wide`, although GTM was provisioned.
- **Hardware.** `config_base.conf` and `BigDB.dat` are links to the `.virtual` files. `config_base.conf.hardware` differs from `.virtual` in 5 lines of 8,276: one value `unique` for `vmw-compat`, `/usr/share/aws/` missing from two directory lists, and two values `false` for `true`. A load on hardware was not run.
- **Duplicated identities.** All 12 `security protocol-inspection compliance-object` names keep every shipped entry. `allowed_list` lists five objects, `insp-id` 10229, 10232, 10430, 10431 and 11804. So the key is the name with `insp-id`, and nothing is replaced.
- **IPS signatures in an SCF.** With AFM on, 1,822 signatures are listed. 197 have `subscription yes`, and these are the 197 that an SCF writes. The shipped file carries the same 197 flags. Six of the seven compliance objects that are written have the flag too.
- **Objects of other modules.** With the second module set, the shipped AFM, IPS, PEM, GTM, CGNAT and iLX types can be read. `list` prints most objects by type. For the types that it does not print, such as `ltm rule`, `sys application template` and `compliance-enums`, one or two objects each were read by name. These cannot be read:

| Not readable on this unit | Count |
|---|---|
| `sys ltcfg-class`, `sys ltcfg-instance`, `sys restricted-module` (no tmsh component) | 49, 48, 17 |
| `sys provision` `am`, `tam`, `vcmp` (no such module allocation) | 3 |
| `ltm profile dns-acceleration`, `traffic-acceleration` (`require provisioning of module(tam)`) | 2 |
| `gtm region` ISP entries: hidden from `list`, but `create` says `already exists`. `isp Comcast` works in a topology record, `region Comcast` does not | 12 |

- **Archives.** A UCS holds none of the 27 shipped files, only `/config/cipher.conf`. A qkview holds `/config/profile_base.conf`, `/config/low_profile_base.conf` and `/config/cipher.conf`, which are copies of shipped files, and `/config/bigpipe/*`, which is the older syntax. It does not hold `/usr/share/defaults`. So a qkview supplies the LTM profiles, and the other base objects must come from the table.

## Profile defaults

Every shipped profile stanza was compared with `tmsh -q list ltm profile KIND all-properties`.

| | |
|---|---|
| Stanzas compared | 119, in the first module set. A stanza written on one line, without fields, is not counted |
| Shipped fields equal | 797 |
| Fields that `list` shows in more detail (nested blocks with added defaults) | 16: `cert-key-chain`, `enforcement`, `explicit-proxy`, `filters` |
| Fields in another unit or form | 4: `cache-size 100` is shown as `100mb` (3 profiles), `sctp` `secret` is shown encrypted |
| Fields not shown without PEM | 2, on `radiusLB-subscriber-aware` |

In the second set `ilx`, `map-t`, `nat-stats` and `pcp` were read as well: 19 shipped fields, all equal. `analytics` can be listed with AVR; its values were not compared. No shipped value was contradicted.

## Reference rows

20 of the 21 rows that needed verification are settled. "Checked" means that a missing name and a name of another kind are refused, and that the target cannot be deleted while it is in use.

| Rows | Result |
|---|---|
| `saas` profiles, 11 rows: `ap-ai` `domain-pool`, `proxy-pool`; `ati` `api-svc-domain-pool`, `bas-domain-pool`, `proxy-pool`; `csd` `api-domain-pool`, `telemetry-domain-pool`, `proxy-pool`; `bd` `shape-protection-pool`, `mobile-shape-protection-pool`, `proxy-pool` | `ltm pool`, checked |
| `security anti-fraud profile` `alert-pool`, `cloud-service-pool` | `ltm pool`, checked |
| `security anti-fraud profile` `rules.<r>.pool` | Not a reference on 21.1: deprecated, any name is taken and `none` is stored |
| `ltm auth profile` `rule` | `ltm rule`, checked, on a root profile and on a child of `ssl_ocsp` |
| `ltm classification ce` `policies` | `ltm policy`. A missing name and an iRule are refused. A policy also needs rules and a suitable `requires`, so no accepted case was committed |
| `ltm cipher group` `exclude`, `require` | `ltm cipher rule`. The commit accepts a missing name or a pool name and stores it, but a cipher rule that is named there cannot be deleted |
| `ltm monitor module-score`, `virtual-location` `pool` | The commit accepts and stores any name, and the pool can still be deleted. A name without a check |
| `vcmp guest` `vlans` | Not measured: the unit has no `vcmp` component |

Other open points of that question:

- `gtm listener` `source-address-translation.pool` accepts an `ltm lsn-pool` with `type snat`; the type is then not stored. The LSN pool cannot be deleted while it is in use. `type lsn` is a syntax error.
- The VLAN lists of a virtual server, a SNAT, a NAT, a route domain and a GTM listener accept a VLAN group and a tunnel. A missing name is refused.
- Every LTM profile kind except `certificate-authority`, `nat-stats` and `pcp` is found by name when it is added to a virtual server. Those three give `The requested virtual server profile … was not found`.

## Not possible on this unit

- `vcmp guest` `vlans`, and a load with the hardware base file: they need BIG-IP hardware.
- Effective values of the two profile kinds that need the `tam` module: the module allocation does not exist on this VE.
