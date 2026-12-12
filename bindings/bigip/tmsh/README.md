# BIG-IP tmsh reference

[Management stack](../layers/README.md) · [Topic index](modules/README.md) · [iControl REST reference](../icontrolrest/README.md)

Browse tmsh commands, configuration objects, utilities and the iRule topics
included in F5's published manuals. Every indexed topic has a deep link.
A local page renders each captured BIG-IP 21.1 help topic, and can supply
the corresponding installed BIG-IP 21.0 manpage when it was collected.

| Start with | Reference |
| --- | --- |
| Syntax for listing or displaying objects | [list](modules/commands.md#topic--list) · [show](modules/commands.md#topic--show) |
| LTM pool and members | [21.1 pool help](topics/ltm--pool.md#help-21-1) · [LTM index](modules/ltm.md) |
| Virtual server and iRule attachments | [21.1 virtual help](topics/ltm--virtual.md#help-21-1) · [21.1 rule help](topics/ltm--rule.md#help-21-1) |
| Monitors | [21.1 HTTP monitor help](topics/ltm--monitor--http.md#help-21-1) |
| Transaction shell | [21.1 cli transaction help](topics/cli--transaction.md#help-21-1) |
| DNS and wide IPs | [GTM index](modules/gtm.md) · [Wide IP A evidence](topics/gtm--wideip--a.md) |
| Firewall and WAF | [Security index](modules/security.md) · [ASM index](modules/asm.md) |
| iRule commands, events and namespaces | [iRule sections in the topic index](modules/README.md) |

## How to read the reference

| Column | Meaning |
| --- | --- |
| Topic | The name from F5's document inventory or the exact `tmsh help` query recorded in the lab. A topic can be a configuration object, a shell command, a utility, or an iRule language entry. |
| F5 reference | Doc inventories labelled v16 and v17. These links use F5's published paths. F5 redirects some paths to its current docs host, which returned HTTP 503 for sampled pages during validation. |
| 21.1 help and supplement | Exit status and locally rendered output from the 21.1.0.1 build 0.0.26 appliance. The supplement records diagnostics and extra built-ins. A failed help query can depend on provisioned modules, command context, or role. |
| 21.0 manpage | The original installed roff was captured from 21.0.0.1 build 0.0.13. Each paired topic shows how to extract and open its manpage. |
| Managed adapter | Fields currently projected from an object by the read-only adapter. F5's manual describes the larger native command surface. |

The combined index includes both available F5 inventories and every topic
in the checked-in lab corpus. The lab checked a narrower topic set on one
standalone 21.1 VE. Complete appliance discovery across other builds,
provisioning profiles, administrative roles and shell modes still needs
version-specific evidence. [Lab evidence](../../../evidence/bigip/questions/pr-2787/README.md#evidence-index)

## Managed adapter

The CLI accepts `tmsh-read` with an explicit qualified object path and one
or more fields. The current carrier for live tmsh reads is SSH. The REST
carrier requires the Bash utility POST, which the stock native transport
blocks. Fixture tests exercise both decoder shapes.

```sh
f5-query tmsh-read pool /Common/checkout --via ssh --host bigip.example.net \
  --field monitor_policy --field members
f5-query tmsh-read virtual /Common/checkout --via ssh --host bigip.example.net \
  --field destination --field rule_paths
```

The driver checks that the result contains a single stanza for the requested
kind and path. It normalises managed names and monitor modes. Projection
depends on the object's available fields. A content digest identifies the
returned snapshot, and a write requires separate authority and revision
evidence. [TmshDriver API](../rendered/rust-api/tcl_bigip_rest/managed/struct.TmshDriver.md) · [Managed layer](../layers/managed-appliance.md)

## Commands, stats and transactions

Use native `list` help for configuration fields and `show` for documented
operational state and stats. The managed adapter supplies an object
projection from `list`. The separate [profiling and stats guide](../layers/profiling.md)
describes the supported connection and iRule timing APIs.

Check the local topic's syntax before planning changes to a collection.
For example, the pool help documents keyed member operations, while iRule
attachment updates have their own command forms. The lab paired changes
with readback and inverse operations. The transaction evidence distinguishes
interactive tmsh from batch invocation and records rollback when a queued
command failed. The stack's live tmsh mutation path remains unqualified.
[Attachment and member evidence](../../../evidence/bigip/questions/pr-2787/README.md#lab-07-ltm-edit-results) · [Estate orchestration](../layers/estate.md)

## Sources and regeneration

- [F5 v16 inventory](https://clouddocs.f5.com/cli/tmsh-reference/v16/objects.inv) and [F5 v17-labelled inventory](https://clouddocs.f5.com/cli/tmsh-reference/latest/objects.inv) are stored as 12 December 2026 snapshots of the available Sphinx indexes. The renderer uses topic document records and omits navigational directory pages and duplicate anchor entries.
- [Captured 21.1 help](../../../evidence/bigip/questions/pr-2787/manpages/tmsh-help-21.1.0.1-0.0.26.txt.gz), [supplement](../../../evidence/bigip/questions/pr-2787/manpages/tmsh-help-supplement-21.1.0.1-0.0.26.txt.gz) and [captured 21.0 roff](../../../evidence/bigip/questions/pr-2787/manpages/tmsh-man-21.0.0.1-0.0.13.roff.gz) provide the local source material. The renderer removes terminal styling and preserves syntax, options, examples and exit status.
- [Adapter coverage data](data/adapter-topics.tsv) records the supported tmsh object projections. A new topic or property needs its own exact request, result and coverage evidence.

```sh
make gen-bigip-tmsh-reference
make check-bigip-tmsh-reference
python3 bindings/bigip/render-tmsh-reference.py --man 'ltm pool' > /tmp/bigip-tmsh-pool.1
man -l /tmp/bigip-tmsh-pool.1
```
