# Which bundled Tcl packages, and which versions, do iApp implementations, iCall and `cli script` provide?

- **Status:** answered on 21.1
- **Asked by:** `docs/work/name-handling/plan.md` Q12 (and the package half of Q22)
- **Waiting on it:** the F5-bundled library model on f5-tcl `scriptd` (owner decision 26 November 2026: versions unknown until measured)
- **Releases wanted:** 21.x only (owner decision, 28 November 2026); 17.1.x and 17.5.x are out of scope for now

## Why it is asked

The packages are modelled with unknown versions; the measured list replaces them.

## What is needed

`package names`, then `package require`, `package present`, `package ifneeded` and `info loaded` for each, in each context.

## Procedure

The cases named in the evidence, run with [`scripts/dev/bigip-probes/bq`](../../../scripts/dev/bigip-probes/bq/README.md).

## Answers

| Date | Release | Context | Result | Evidence |
|---|---|---|---|---|
| 2026-11-28 | 21.1.0.1 build 0.0.26 | iApp, iCall | About 40 packages, from `/usr/share/compat-tcl8.4`: `uri 1.2.1`, `http 2.5.2`, `sha256 1.0.3`, `uuencode 1.1.5`, `base64 2.4.2`, `md5 2.0.7`, `tls 1.6.1`, `iapp 1.5.3` present (index also offers 1.5.6), tclxml 3.2 and more; `TclCurl` (wrong ELF class), `tclperl` (undefined symbol) and `tcltest` (`can't read "debug"`) fail to load. Full lists in the evidence. | [packages-iapp](../../tcl/bigip-bq-packages-iapp.md) · [packages-icall](../../tcl/bigip-bq-packages-icall.md) |
| 2026-11-28 | 21.1.0.1 build 0.0.26 | cli, tclsh 8.4 | `package names` is only `Tcl` until something is required. | [packages-cli](../../tcl/bigip-bq-packages-cli.md) · [packages-tclsh84](../../tcl/bigip-bq-packages-tclsh84.md) |
| 2026-11-28 | 21.1.0.1 build 0.0.26 | cli | Correction to the row above: `package require uri` works in a `cli script` without sourcing anything (1.2.1, `uri::split` runs); `package unknown` is `tclPkgUnknown` and `auto_path` starts with `/usr/share/compat-tcl8.4/`, so packages load on demand and `package names` grows to 42. | [cli-package-index](../../tcl/bigip-bq-cli-package-index.md) |

All evidence files for this question:

- [cli-package-index](../../tcl/bigip-bq-cli-package-index.md)
- [packages-cli](../../tcl/bigip-bq-packages-cli.md)
- [packages-iapp](../../tcl/bigip-bq-packages-iapp.md)
- [packages-icall](../../tcl/bigip-bq-packages-icall.md)
- [packages-tclsh84](../../tcl/bigip-bq-packages-tclsh84.md)

## Original question text

Copied verbatim from the source document when the question moved here (2026-11-28), including its procedure, so the check can be rerun on another release.

From `docs/work/name-handling/plan.md` Q12:

```markdown
- **Q12. F5-bundled packages in the iApp context.** Which versions of `http`, `uri`, `uuencode`, `sha256` and the other packages that `package names` lists in an iApp implementation ship with each supported BIG-IP release? Are they F5's own copies or tcllib's?

  **Open.** For now they are modelled as F5-bundled libraries on f5-tcl `scriptd` with unknown versions (owner decision, 26 November 2026). For an agent with the lab BIG-IP on `tank`, in an iApp template's implementation and in a `cli script`:
  - run `package names`, then `package require` each name;
  - record `package present`, `info loaded`, and the `package ifneeded` script for each package;
  - record the results under `evidence/bigip/`, and replace the unknown versions with the measured ones.
```

From `docs/work/name-handling/plan.md` Q22:

```markdown
- **Q22. The `f5.iapp` helper library.** Find its versions and how it is included, the variable shape a presentation table produces, and whether any template has a `macro` section. Probe together with Q12. **Open**, for a lab probe ([361](../../design/registry/model/361-spectcl-f5-iapps-tmsh.md)).
```


## What the answers mean

The bundle is tcllib-derived copies with tcllib version numbers; several ship broken. All three contexts can load it; iApp and iCall preload the index, `cli script` loads on demand.

## Still open

Nothing for 21.x.
