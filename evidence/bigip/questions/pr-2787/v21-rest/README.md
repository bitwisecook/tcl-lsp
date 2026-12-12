# BIG-IP v21 REST discovery captures

The manual now indexes **1,937 paths and templates** on BIG-IP VE 21.1.0.1
build 0.0.26. The four authenticated profiles contain **1,882 distinct
advertised paths** and **55 additional templates** in their
union. Each profile retains its own method results. Both running guests
reported the same release and build. The original authenticated LAB-02
capture and the subsequent anonymous controls are preserved.

## Capture files

| 21.1.0.1 build 0.0.26 profile | Advertised paths | Route TSV, OPTIONS, dynamic templates and resolvers |
| --- | ---: | --- |
| Standalone · LTM/APM/ASM nominal | 1,876 | [Routes](../LAB-02-21.1.0.1-0.0.26-routes.tsv) · [OPTIONS](21.1.0.1-0.0.26-standalone-admin-all-options.jsonl.gz) · [Templates](dynamic-templates.tsv) · [tm](../routes/inventory-tm.http.gz) · [shared](../routes/inventory-shared.http.gz) · [cm](../routes/inventory-cm.http.gz) · [Manifest](21.1.0.1-0.0.26-standalone-admin-all-manifest.json) |
| VM 212 · LTM nominal · trust-only, disconnected · no licence | 1,876 | [Routes](vm212-ha-seed/routes.tsv) · [OPTIONS](vm212-ha-seed/options.jsonl.gz) · [Templates](vm212-ha-seed/dynamic-templates.tsv) · [tm](vm212-ha-seed/resolver-tm.http.gz) · [shared](vm212-ha-seed/resolver-shared.http.gz) · [cm](vm212-ha-seed/resolver-cm.http.gz) · [Manifest](vm212-ha-seed-manifest.json) |
| VM 211 · LTM/APM/ASM/GTM nominal · sync-only, disconnected | 1,878 | [Routes](vm211-gtm-sync-only/routes.tsv) · [OPTIONS](vm211-gtm-sync-only/options.jsonl.gz) · [Templates](vm211-gtm-sync-only/dynamic-templates.tsv) · [tm](vm211-gtm-sync-only/resolver-tm.http.gz) · [shared](vm211-gtm-sync-only/resolver-shared.http.gz) · [cm](vm211-gtm-sync-only/resolver-cm.http.gz) · [Manifest](vm211-gtm-sync-only-manifest.json) |
| VM 211 · LTM/APM/ASM/GTM/AFM nominal · sync-only, disconnected | 1,882 | [Routes](vm211-afm-nominal/routes.tsv) · [OPTIONS](vm211-afm-nominal/options.jsonl.gz) · [Templates](vm211-afm-nominal/dynamic-templates.tsv) · [tm](vm211-afm-nominal/resolver-tm.http.gz) · [shared](vm211-afm-nominal/resolver-shared.http.gz) · [cm](vm211-afm-nominal/resolver-cm.http.gz) · [Manifest](vm211-afm-nominal-manifest.json) |

[All namespace counts](namespace-counts.tsv) · [Documented endpoints still open](documented-open.tsv) ·
[21.0.0.1 build 0.0.13 manpage-only manifest](21.0.0.1-0.0.13-manpages-manifest.json)

## Counts by namespace

Each cell shows advertised paths and additional templates recovered in that profile.

| Product area | Namespace | Standalone | VM 212 LTM | VM 211 GTM | VM 211 AFM |
| --- | --- | ---: | ---: | ---: | ---: |
| SYS | `/mgmt/tm/sys` | 246 + 4 | 246 + 0 | 246 + 0 | 246 + 0 |
| CM | `/mgmt/cm` | 14 + 0 | 14 + 0 | 14 + 0 | 14 + 0 |
| CM | `/mgmt/tm/cm` | 17 + 0 | 17 + 5 | 17 + 5 | 17 + 5 |
| LTM | `/mgmt/tm/ltm` | 287 + 19 | 287 + 1 | 289 + 9 | 289 + 9 |
| GTM/DNS | `/mgmt/tm/gtm` | 78 + 0 | 78 + 0 | 78 + 0 | 78 + 2 |
| AFM and security | `/mgmt/tm/security` | 208 + 0 | 208 + 0 | 208 + 0 | 208 + 10 |
| APM | `/mgmt/tm/apm` | 229 + 0 | 229 + 0 | 229 + 5 | 229 + 5 |
| APM access workers | `/mgmt/tm/access` | 22 + 0 | 22 + 0 | 22 + 0 | 22 + 0 |
| PEM | `/mgmt/tm/pem` | 50 + 0 | 50 + 0 | 50 + 0 | 54 + 0 |
| Shared, including UCS downloads | `/mgmt/shared` | 143 + 2 | 143 + 0 | 143 + 0 | 143 + 0 |
| System tasks | `/mgmt/tm/task` | 1 + 3 | 1 + 1 | 1 + 1 | 1 + 1 |
| Transactions | `/mgmt/tm/transaction` | 1 + 3 | 1 + 0 | 1 + 0 | 1 + 0 |
| Networking | `/mgmt/tm/net` | 104 + 1 | 104 + 0 | 104 + 0 | 104 + 1 |

The AFM/security row covers the broader security namespace. APM access
uses its own REST namespace. The UCS download worker is shared, and the
UCS task and result children are under the TMOS task namespace.

## What changed between profiles

The three direct resolvers on both guests returned 1,719 TM, 143 shared
and 14 CM paths. After normalising provider identifiers, the top-level
path sets match the preserved standalone capture. Directory traversal
on VM 211 located the two LTM classification stats children
`/mgmt/tm/ltm/classification/stats/stats` and
`/mgmt/tm/ltm/classification/updates/stats`. Their OPTIONS returned 400
and 403, respectively, with GTM nominal before AFM provisioning.
When AFM was nominal, a further directory GET on `/mgmt/tm/pem/stats`
returned four PEM stats child paths. PEM remained at level none. Those
links are evidence of visible workers under that profile. The PEM policy
collection continued to return a non-success result.

| Profile | 200 | 400 | 403 | 404 | 406 | Other or transport error |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| 21.1.0.1-0.0.26-standalone-admin-all | 1,130 | 573 | 2 | 165 | 6 | 0 |
| vm212-ha-seed | 714 | 601 | 2 | 552 | 7 | 0 |
| vm211-gtm-sync-only | 1,210 | 582 | 3 | 76 | 7 | 0 |
| vm211-afm-nominal | 1,412 | 434 | 3 | 26 | 7 | 0 |

VM 212 showed `NO LICENSE` and had only LTM nominal. Its Administrator
OPTIONS for the GTM Wide IP and APM access-profile collections returned
404. On VM 211 with GTM and APM nominal those requests returned 200.
The access worker `/mgmt/tm/access/usecase-pack-info` advertised
GET, POST, PUT and PATCH on both guests. The AFM profile also has its
separate GET control for that worker. Write methods were recorded as
advertisements where present.

In both current profiles the Guest could read `/mgmt/tm/sys/version`
but received 401 on GET and OPTIONS for the three top-level resolver
roots. The Administrator GETs returned 200 for all three. These are
role observations on the pinned HTTPS loopback transport.
[VM 211 Guest controls](vm211-gtm-sync-only/discovery.jsonl.gz) ·
[VM 212 Guest controls](vm212-ha-seed/discovery.jsonl.gz)

The earlier 8 December report lists 1,942 advertised routes and 2,108
total rows. Its path-set artifact was unavailable in the branch, the
referenced PR and the local sources checked. The earlier advertised
count exceeds the 1,876 direct-resolver count by 66. Route identities
and the reason for that difference remain open.
[Earlier discovery notes](../../../../../docs/design/f5/bigip-rest-workspace-sync.md#big-ip-211-rest-discovery-evidence)

## Discovery and exercised methods

The current sweeps traversed same-origin directory links in the required
areas and followed same-collection continuation links. The directory
records give each original sanitised link, canonical path, GET result
and count of rejected links. The top-level HTTP files retain the native
resolver envelope with same-origin provider identifiers redacted. The
redaction can change the rendered length relative to the received
Content-Length. Top-level roots returned no continuation.
Collection reads followed the advertised `nextLink` for LTM pools and
APM access profiles. The manifests record traversal limits and pending
work. The original standalone sweep did not retain Content-Type, so
its enriched OPTIONS JSONL uses `mediaType: null`. The recent sweeps
retained each OPTIONS status, Allow, media type, API status, body-read
limit, and redacted error envelope.

The dynamic TSVs keep vendor methods, OPTIONS Allow and successful
exercised methods in separate columns. They include self-links, nested
pool members, APM policy references, CM device-group children, stats
links and historical UCS task/result links. Concrete examples use
synthetic or anonymised keys. Evidence cells cite the capture file and
one-based decompressed record or request line. Failed method attempts
remain in the JSONL with their statuses. Historical mutation results
belong to the original fixtures. This inventory issued GET and OPTIONS.

[Historical exchanges](historical-exchanges.jsonl.gz) · [Original sweep transcript](../raw/02-route-sweep.txt.gz) ·
[Capture command](collect-authenticated.py) · [Original capture driver](../collect_routes.py)

## Lab state and remaining gaps

Proxmox identified both running guests and their three NICs. VM 212’s
management address was confirmed through the unlocked VGA console. The
dedicated RSA public key was installed online, and a root login used the
SSH host fingerprint verified through that console. Both guests first
returned 401 without a REST credential. The authenticated runs used
temporary local users with all-partitions scope and verified that each
account was absent after capture. A user-only configuration save cleared
stale account records from the authoritative saved user file. Account
setup and cleanup were separate
from the inventory exchanges. [VM 211 anonymous controls](vm211-gtm-sync-only/access-attempts.jsonl) ·
[VM 212 anonymous controls](vm212-ha-seed/access-attempts.jsonl)

The AFM run used a Proxmox recovery snapshot and verified positive AFM
resource allocation before capture. A disabled, unbound synthetic GTM
A Wide IP provided a keyed item and stats control. The provisioning and
fixture receipt records the inverse and service health.
[AFM provisioning and restoration](vm211-afm-nominal/provisioning.txt)

- PEM stayed unprovisioned. No PEM entitlement was found on VM 211, and
  VM 212 had no licence. Worker advertisement and the 404 responses are
  recorded. A licensed PEM profile and its dynamic children remain open.
- Both peers reported disconnected. Connected HA, clustering and
  peer-dependent discovery remain open, as do management-interface,
  operator and narrower partition-role comparisons.
- No accessible alternate v21 build or worker hotfix was present. The
  historical 21.0.0.1 installed manpages establish CLI provenance. The
  earlier 1,942-route path set and the documented-open REST candidates
  still need authenticated evidence.
