# Lab request for the BIG-IP v21 REST endpoint inventory

Extend [LAB-02](../../../docs/design/f5/bigip-lab-evidence-register.md#start-with-the-shared-inputs)
so the manual generator can list endpoint templates by exact TMOS build and
provisioning. Start from the [current v21 inventory](modules/v21.md) and
its [raw evidence](../../../evidence/bigip/questions/pr-2787/README.md#evidence-index).
Preserve the supplied captures and report gaps for configurations the lab
cannot provide.

## Returned evidence

[Build and profile manifests, route files, dynamic templates and open
gaps](../../../evidence/bigip/questions/pr-2787/v21-rest/README.md) record
the authenticated standalone capture and the live access outcomes.
The generated [v21 inventory](modules/v21.md#build-and-provisioning-evidence)
links each manifest.

## Priority matrix

| Axis | Evidence to return |
| --- | --- |
| Versions | Each available 21.0.x and 21.1.x build, other available v21 builds, and any hotfix that changes a worker. Record the full build and hotfix identity. |
| Provisioning | Cover SYS, CM, LTM, GTM/DNS, AFM, APM and PEM. Include both CM roots, APM access workers and AFM security workers. Identify cross-namespace ownership from evidence. Record disabled, unavailable and licensed-but-unprovisioned cases. Use already provisioned lab images. |
| Topology | Record standalone, HA and clustered configurations where available. Mark peer-dependent discovery as open when the lab lacks a peer. |
| Roles | Start with admin [All] for discovery and compare read or operator roles where routes differ. Record role, partition scope and whether the request used the management interface or appliance loopback. |

## What to collect

1. Save raw resolver responses for `/mgmt/tm`, `/mgmt/shared` and `/mgmt/cm`.
   Follow same-origin directory and pagination links. Keep the original
   advertised link and the canonical path. Reconcile this capture against the
   earlier 1,942-route report if that raw inventory is available.
2. Record OPTIONS status, Allow, media type and API status for each advertised
   path. Preserve denials and errors. Keep advertised methods separate from
   methods actually exercised.
3. Discover dynamic paths from sanitised self-links, subcollection references,
   stats links, task results and vendor documentation. Record each template
   with a redacted representative path and its discovery source. Include
   item keys in partition folders, nested members, and action or result children.
4. For documented routes absent from the capture, record the attempted
   discovery, build, provisioning and access context. Leave unresolved rows
   open. Keep this inventory pass read-only and use separate approved lab
   qualification for any mutation semantics.

## Return files

- One route TSV per build and provisioning profile using the [existing column layout](../../../evidence/bigip/questions/pr-2787/LAB-02-21.1.0.1-0.0.26-routes.tsv).
- Matching sanitised OPTIONS JSONL and raw resolver responses with one record
  per advertised path. Retain the discovery command and any pagination or
  truncation evidence. [Existing OPTIONS capture](../../../evidence/bigip/questions/pr-2787/LAB-02-options.jsonl.gz)
- A template TSV with columns `path_template`, `example_path`, `namespace`,
  `product_area`, `route_kind`, `documented_methods`,
  `advertised_methods`, `exercised_methods` and `evidence`. Supply raw
  evidence links for exercised methods and explicit unknowns where necessary.
- A capture manifest with release, exact build, hotfix, platform, provisioning,
  topology, role and partition, date, and expected totals per resolver.
  Redact credentials, tokens and customer identifiers.
