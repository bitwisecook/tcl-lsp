# Which base objects and selected field defaults ship with BIG-IP 21.1?

- **Status:** answered on 21.1 for VE; a load on hardware needs hardware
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
| 2026-12-07 | 21.1.0.1 build 0.0.26, VE, LTM/APM/ASM | Owner's ISO capture, with `rpm` and read-only `tmsh list` checks on the lab unit | The loader lists in `tmsh` name 27 shipped files (`f5base`, `cec`, `ips`, `sod`, `monitors`, `gtm`). These hold 9,512 stanzas with 9,493 distinct identities, 12 of them duplicated in `ips_base.conf`. 6,620 identities are listed on the unit, 2,865 cannot be listed without other modules, and 8 are absent. Compared with the 17.1 fixture's 9,451 identities: 9,376 in both, 117 added and 75 removed. Of 6,276 fixture field rows on retained objects, 6,250 are equal, 7 differ only in quoted whitespace, 13 changed and 6 are missing, 5 of those being fixture parse errors. `wam_base.conf` and the `bigip_base.conf` starting file are shipped but not loaded. | [Shipped base objects](../shipped-base-objects-21.1.md) |
| 2026-12-07 | 21.1.0.1 build 0.0.26, VE, LTM/APM/ASM | One owner-approved SCF export of the running configuration: `tmsh save sys config file bnc8_scf no-passphrase`, which wrote `/var/local/scf/bnc8_scf` and `.tar`, both deleted afterwards | Of 9,493 shipped identities, 9,210 are absent from the SCF and 283 are written: 197 IPS signatures in a re-serialised form, 39 `device-id attribute`, 8 `sys provision` and others. No shipped `ltm` object is written: no profiles, rules, persistence profiles, ciphers, monitors or classification applications. Of the fixture's identities, 64 of 1,780 field-bearing and 219 of 7,671 without fields appear. On the 283 written objects, 125 shipped fields are written unchanged, 25 differ, 62 are not written, and 9 written fields are not in the shipped stanza. | [Shipped base objects: SCF export](../shipped-base-objects-21.1.md#scf-export) |
| 2026-12-24 | 21.1.0.4 build 0.0.3 | VE, AFM, CGNAT, FPS, iLX, AVR, PEM and GTM | Load lists, duplicated objects, the 197 IPS signatures, UCS and qkview contents, and the objects of the other modules are answered | [Base objects](../lab3-2026-12-24/README.md#base-objects) |

## What the answers mean

A complete result supplies the 21.1 inputs and acceptance examples for a
reproducible base-object extractor. Coverage is specific to the recorded build
and module set. The existing 17.1 comparison remains available.

The 21.1 extractor's input is the three `tmsh` load lists, not every
`*_base.conf` file in `/usr/share/defaults`. `wam_base.conf` ships but is not
loaded. The fixture's 59 `wam` identities are therefore stale on 21.1, as are
13 identities that came from a device's own configuration: users, the device,
folders, the management address and similar objects. The files the fixture
covered are almost unchanged. Excluding the monitor and GTM files, which the
fixture never read, 14 objects were added, such as `s3-tcp`, `clientssl-legacy`,
`serverssl-legacy` and `f5-cc-ciphers`. 4 cloud-services objects were removed.
Of the field differences, 8 are real changes: the `httpd` configuration classes
and the URL filter category lists. Five other changes are descriptions that the
fixture cut short.

The lookup matches names exactly as they are spelled in the base file.
`/Common/_sys_https_redirect` and `f5-default` are not found, although
`_sys_https_redirect` and `/Common/f5-default` are. A consumer that normalises
SCF references to one spelling will miss shipped objects unless the identity
table is normalised the same way.

The SCF export shows that an SCF leaves out almost all of the shipped set,
including every shipped `ltm` object. So the identity fallback is needed for
everything an LTM reference can name. A small set of shipped objects is
written: IPS signatures, device-ID attributes, provisioning and a few APM, AFM
and network objects. Some of their fields are written in a different lexical
form from the base file. A consumer that reads such an SCF should take the
written object over the shipped one, as the module's precedence rule already
says. It should not assume that the written lexemes match the base file.

## Still open

- The conditions that select the base, high and wide load lists, and the
  effective objects of modules not provisioned on the lab unit: AFM/IPS
  (`security protocol-inspection`), PEM, GTM and ILX. On this unit 2,865
  identities cannot be addressed.
- Which of the 12 duplicated `compliance-object` identities takes effect.
- Why the SCF writes 197 of the 1,822 shipped IPS signatures, and the other
  written shipped objects. The reason may be update or subscription state, or
  a runtime change.
- The case where a qkview or UCS supplies a shipped object was not tested.
- Hardware platforms, which use `config_base.conf.hardware`.

**24 December 2026:** every point above is answered for VE in [Base objects](../lab3-2026-12-24/README.md#base-objects). A load on a hardware platform is left; the hardware file differs in 5 lines.
