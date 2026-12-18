# BIG-IP VEX

[`bigip_conf::vex`](https://github.com/bitwisecook/bigip-conf-rs/blob/main/crates/bigip-conf/src/vex.rs) evaluates reviewed advisory rules offline against individual
BIG-IP snapshots. The native and browser reports consume those findings in
the Security panel. The Python report uses the same evaluator through
`_engine`. The native CLI and the LSP command use the official Rust
`cyclonedx-bom` crate to write CycloneDX 1.6 JSON. The parser enables that
dependency through its `vex-export` feature in export hosts.
[CycloneDX Rust SDK](https://crates.io/crates/cyclonedx-bom)

## Advisory rules

The JSON array below illustrates the format with a fictional advisory. Each
`affected` entry is a half-open range with an inclusive `min` and an
exclusive `before`. Use three or four numeric TMOS components. Supply a
separate range for every reviewed release branch.

```json
[
  {
    "id": "CVE-2099-0001",
    "advisory": "https://example.com/advisory",
    "affected": [{ "min": "16.1.0", "before": "16.1.4" }],
    "requires": [
      { "kind": "module_provisioned", "module": "ltm" },
      {
        "kind": "option_configured",
        "module": "ltm",
        "objectType": "virtual",
        "property": "ip-protocol",
        "equals": "udp"
      }
    ]
  }
]
```

Each member of `requires` must be independently necessary for the CVE to
apply. Review rules against the vendor advisory, including affected releases
and implicit settings. Omit `equals` for a rule that tests whether a
top-level property is explicitly configured. Use `missingIsSafe: true` only
when the advisory or version-specific configuration semantics establish that
an omitted property cannot satisfy the prerequisite. With `equals`, values
must be single unescaped scalar tokens and comparison is case-sensitive.
Object types and top-level properties must be registered in the BIG-IP
registry.

Set `matchIsExploitable: true` only when an affected release and all the
encoded prerequisites establish potential exploitability. By default a
match remains `in_triage` for manual review. Options match independently
across objects. Express only requirements that hold independently at device
scope. Runtime attachment, licensing, alternate conditions, and inherited
value resolution require additional evidence.

## Evidence and output

- Version comes from agreeing top-level `#TMSH-VERSION:` headers with a
  full TMOS release. Missing, malformed, or conflicting versions and
  unreviewed releases are `in_triage`. Unreadable or structurally incomplete
  config also stays in triage.
- Explicit `sys provision <module> { level none }` supports exclusion.
  Missing, unknown, or conflicting provisioning levels leave the module
  prerequisite indeterminate.
- A configured property matching the rule in any relevant stanza satisfies
  that prerequisite. Ruling the property out requires a complete snapshot
  across all relevant objects and partitions. An omitted value remains
  indeterminate unless the rule establishes that omission is safe.
- A ruled-out prerequisite yields `not_affected` and
  `requires_configuration`. If every prerequisite matches and the rule
  marks the result conclusive, the state is `exploitable`. Other results
  remain `in_triage`.
- Each exported device has its own CycloneDX component. Every vulnerability
  assessment points to exactly one component through `affects[].ref`.
  Analysis detail identifies the prerequisite and evidence status while
  keeping raw configuration values out of the document.

## Report editing

Both report generator backends take the same optional rules JSON and snapshot
coverage setting. They use the same Rust evaluator to produce the report's
automated findings. The shared standalone report editor keeps one current
statement per CVE and device and retains the generated finding as evidence
when a manual or imported statement takes precedence.

The editor imports device-scoped CycloneDX JSON after the user selects a
source component and confirms the target device. It rejects conflicting
TMOS versions, duplicate reviews, and affected-version lists that require
additional interpretation. Manual authoring supports `in_triage`,
`exploitable`, `not_affected`, `resolved`, and `false_positive`.

The portable HTML copy uses the initial rendered report markup and embeds
only the added statements in an escaped JSON script element. The report can
restore those statements on opening in another browser while keeping the
original automated evidence. CycloneDX export takes the effective statement
per CVE and device and includes the origin and automated evidence for
overridden findings. Both operations run in the browser regardless of whether
the optional query console is present.

## Starter advisory

F5's CVE record for CVE-2024-25560 identifies AFM licensing and provisioning as
prerequisites. The bundled rule uses the 16.1 and 17.1 bounds in that record,
and the 15.1 bound from NVD. It rules the CVE out when AFM is explicitly
unprovisioned. Licensing still needs review when AFM is provisioned.
[F5 advisory](https://my.f5.com/manage/s/article/K000139037) ·
[CVE record](https://www.cve.org/CVERecord?id=CVE-2024-25560) ·
[NVD](https://nvd.nist.gov/vuln/detail/CVE-2024-25560)
