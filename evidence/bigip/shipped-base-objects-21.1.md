# Shipped base objects on BIG-IP 21.1

Measured on 7 December 2026. Answers
[which base objects and selected field defaults ship with BIG-IP 21.1](questions/21-1-shipped-base-objects.md).

## Assumptions

- **Release.** BIG-IP 21.1.0.1 build 0.0.26 (Point Release 1, built 14 July 2026). The shipped files come from the
  owner's private extraction of that build's ISO. The live check used the BIG-IP VE lab guest on `tank`, where
  `tmsh show sys version` reported the same version and build with the FIPS module.
- **Platform and modules.** Virtual Edition: `/defaults/config_base.conf` links to `config_base.conf.virtual`. LTM,
  APM and ASM were provisioned at nominal level. No other module was provisioned.
- **Access.** On the appliance, only file reads, `rpm -qf`, `rpm -V` and `tmsh list` were run. No object was created
  or modified, and the configuration was never saved.
- **What was not reached.** No SCF was exported, because that needs a `save` command. Field omission from an SCF is
  therefore inferred from the files that the loader reads before `bigip.conf`. No SCF write was observed.

## Shipped files and load order

`libtmsh.so` refers to three load lists, `/defaults/system_files_base`, `/defaults/system_files_high` and
`/defaults/system_files_wide`. The user files follow them in its string table: `bigip_base.conf`, `bigip.conf`,
`bigip_gtm.conf`, `bigip_user.conf` and others. All three lists belong to `tmsh-21.1.0.1-0.0.26`. On this build,
`/defaults` resolves to `/usr/share/defaults`.

| List | Entries (package) |
|---|---|
| `system_files_base` | `asm_base`, `config_base`, `ipfix_ie_base`, `ipfix_ie_f5base`, `low_profile_base`, `low_security_base`, `policy_base` (all `f5base`) |
| `system_files_high` | `analytics_base`, `apm_base`, `apm_oauth_base`, `apm_pua_ssh_base`, `apm_saml_base`, `app_template_base`, `pem_base`, `profile_base`, `sandbox_base`, `security_base`, `urldb_base`, `cipher.conf`, `ilx_base`, `integrated_auth.conf` (`f5base`); `classification_base` (`cec`); `ips_base` (`ips`); `daemon.conf` (`sod`); `/usr/share/monitors/base_monitors.conf` (`monitors`); and the runtime files `/var/libdata/dpi/conf/classification_update.conf` and `/var/libdata/ips/ips_update.conf` |
| `system_files_wide` | `/usr/local/gtm/include/gtm_base_region_isp.conf` (`gtm`), `/usr/share/monitors/gtm_base_monitors.conf` (`monitors`) |

The `.conf` suffix is omitted from the `*_base` names. All files except the two monitor files and the GTM region file
are in `/defaults`. The lists contain 27 shipped files. The two update files were empty on the appliance and are not
counted. `rpm -V` reported no change to any listed shipped file. The files in `/usr/share/defaults` matched the ISO
extraction byte for byte.

These shipped files do not appear in any load list:

- `wam_base.conf` (`f5base`, 59 stanzas). `tmsh list wam policy` returns `Syntax Error: "wam" unexpected argument`.
- `/usr/share/defaults/bigip_base.conf` (`f5config`, 4 stanzas: `sys provision ltm`, `net self-allow`, `sys snmp`
  and `sys software update`). It is the starting point for the device's own `/config/bigip_base.conf`, which the
  loader reads as a user file.
- `/config/profile_base.conf`, `/config/low_profile_base.conf`, `/config/cipher.conf` and `/config/daemon.conf`
  are byte-identical copies of the `/usr/share/defaults` files.
- `/config/bigpipe/*.conf` (`f5base`, `f5config`, `monitors`) use the older bigpipe syntax
  (`profile fastL4 fastL4 { reset on timeout enable ... }`). The bigpipe `profile_base.conf` differs from the tmsh
  file of the same name.

The conditions under which the base, high and wide lists are applied were not determined. On this appliance,
objects from the base and high lists are present. GTM objects from the wide list cannot be addressed because GTM is
not provisioned.

## Inventory

The private projection reads the 27 files in list order. Each top-level stanza is identified by `(module, object
type, name)`. The header words, with quotes and backslash escapes removed, supply the module, the type and the name.
The name is the last word. For a two-word header such as `cli preference`, the second word is both the type and the
name, as in the 17.1 fixture. Names are compared as `/Common/<name>` when unqualified.

| Count | Value |
|---|---|
| Stanzas loaded | 9,512 |
| Distinct identities | 9,493 |
| Duplicated identities | 12, all `security protocol-inspection compliance-object` in `ips_base.conf` (for example `/Common/allowed_list` five times with different `insp-id`). Their effective precedence is unknown because AFM is not provisioned. |
| Stanzas without braces | 1: `apm swg-scheme default description "Default swg scheme"` in `urldb_base.conf`. `tmsh list` shows it as `apm swg-scheme default { description "Default swg scheme" }`. |
| Largest sources | `classification_base` 4,931, `ips_base` 2,298, `security_base` 477, `ipfix_ie_base` 397, `profile_base` 251, `urldb_base` 219, `config_base` 172 |

Each identity's type was listed with read-only `tmsh -q list <module> <type>`:

| Result on this appliance | Identities |
|---|---|
| Listed | 6,620 |
| Type not addressable (module not provisioned: `security protocol-inspection` 2,298, other `security` 267, `pem` 130, `sys ltcfg-*` and `restricted-module` 114, `gtm` 46, `ltm` 9 in seven profile kinds plus `alg-log-profile` and `lsn-log-profile`, `ilx` 1) | 2,865 |
| Type listed, object absent | 8: `sys provision am`, `tam` and `vcmp` (`The requested module allocation (vcmp) was not found`), `security analytics settings`, and `apm url-filter` `allow-all`, `block-all`, `basic-security` and `default` |

## Comparison with the 17.1 fixture

The embedded fixture has 1,780 objects with fields, 7,669 identities without fields, and two hand-verified monitors.
That makes 9,451 identities, with no overlap after normalisation to `/Common`.

| Change | Count | Detail |
|---|---|---|
| In both | 9,376 | |
| Added in 21.1 | 117 | `base_monitors.conf` 57 and the two wide-list files 46 (34 + 12), which the fixture never read. Also 14 objects in files the fixture covered: `ltm profile client-ssl clientssl-legacy` and `s3-default-clientssl`, `server-ssl serverssl-legacy`, `tcp s3-tcp`, `json`, `sse`, `aimcp`, `api-protection profile apiprotection`, `ltm persistence mcp`, `ltm cipher rule` and `group` `f5-cc-ciphers`, `apm swg-scheme default`, and `sys url-db url-category Cryptocurrency` and `Crypto_Mining` |
| Removed in 21.1 | 75 | 59 from `wam_base.conf`, which is not loaded. 3 from the `bigip_base.conf` starting point. 9 device-generated objects: `auth user admin` and `root`, `cm device bigip1`, `sys folder /` and `/Common`, `sys management-ip 192.168.1.245/24`, `sys management-dhcp`, `sys fpga firmware-config` and `security firewall management-ip-rules`. 4 cloud-services objects no longer shipped: `f5-credential-stuffing-cloud-app` and three endpoints. |

The fixture has 6,584 field rows. 6,276 belong to the 1,708 field-bearing objects that 21.1 still loads. Fields were
compared after collapsing whitespace outside quoted strings and removing one outer brace pair:

| Field result | Rows |
|---|---|
| Equal (including the 15 `nowrite nodelete` rule flags and every retained `when` event) | 6,250 |
| Equal apart from line breaks inside a quoted string | 7 |
| Changed | 13: `sys ltcfg-class httpd` `constraints` and `fields`, and `sys ltcfg-instance httpd` `fields` (new API rate-limit, per-client connection, worker and request-timeout settings); 5 `apm url-filter` category lists (add `Cryptocurrency` and/or `Crypto_Mining`); 5 `security bot-defense micro-service` descriptions, which the fixture cut at the first blank line inside the quoted text |
| Missing in 21.1 | 6: 5 fields named `When`, which are words from those cut descriptions rather than fields, and `sys provision ltm level`, which is in the `bigip_base.conf` starting point rather than a loaded base file |

## Public lookup example

The current fixture lookups were called from a scratch crate that depends on `tcl-bigip-schema`:

```text
is_base_object(ltm, profile tcp, tcp)                      = true
is_base_object(ltm, profile tcp, s3-tcp)                   = false   # shipped in 21.1 profile_base.conf
is_base_object(ltm, rule, _sys_https_redirect)             = true
is_base_object(ltm, rule, /Common/_sys_https_redirect)     = false
is_base_object(ltm, cipher group, /Common/f5-default)      = true
is_base_object(ltm, cipher group, f5-default)              = false
is_base_object(ltm, monitor http, /Common/http)            = true    # VERIFIED_MONITORS
```

On 21.1, an SCF virtual server that uses `profiles { s3-tcp { } }` names a shipped object, and
`tmsh list ltm profile tcp s3-tcp` lists it. The current table does not know it. Lookups match the name exactly as
spelled in the base file, so the qualified and unqualified spellings of the same shipped object give different
answers. The case where a qkview or UCS supplies the object was not tested.
