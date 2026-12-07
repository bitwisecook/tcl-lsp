# C83 equivalent `package ifneeded` identity: off-tree design

## Oracle and present owners

Pinned C Tcl 9.0.5 oracle control: The exact control is `/tmp/tcl-since-225/2213/raw-version-control.tcl`; its C 9.0.5 stdout receipt is `/tmp/tcl-since-225/2213/raw-version-control-C-9.0.5.stdout`, which contains `1.0 {set ::second two} {set ::second two}` for registrations `1.0` then `1.0.0`: one displayed entry keeps first spelling, and querying either spelling returns the replacement script. The Tcl 9 suffix version control confirms `1.2+x` and `1.2+y` are equivalent and the first spelling survives. The C79 receipts under this directory additionally establish the listing contract: versions are emitted in registration order; replacement does not move an entry; forget removes its entries; re-registration gets new slots; a provided-only version is not in `package versions`.

Current indices:

- Standalone `runtime/rust/src/cmd_package.rs`: global `BTreeMap<(Vec<u8>, Vec<u8>), Vec<u8>>` keyed by raw `(name, version)`. `ifneeded` inserts/gets raw keys; `versions` scans the full global key set and filters by name; `best_ifneeded` scans all package keys and then clones candidates. Raw aliases therefore coexist, and selection later sees aliases as equal.
- VM `rust/tcl-vm/src/interp.rs`: outer `HashMap<name, HashMap<raw_version, script>>`. Registration/get already route directly to one package and one version, so they do not scan unrelated packages. `package_ifneeded_versions` returns inner raw keys; `selected_loader` then calls the shared release-aware selector. The adapter's `package versions` currently merges provided-only versions and numerically sorts, while C79 says that command should show only registered ifneeded slots in registration order.
- Both candidate selection paths already use shared release-aware `select_package_version_for` / `select_package_version_exact_for`. Keep those as the authority for numeric, stable/prerelease, exact and suffix ranking; the identity key must never become a version sort key.

## Recommended representation

Add/finish one shared `tcl_dialect::package_version_key_for(version, release)` primitive over `ParsedVersion::parse_for`, then use a canonical key for lookup and preserve the original display spelling only when it differs from the key.

For each registration store:

```text
key: canonical identity under Tcl's parsed comparison
value: { script, ordinal, display_override? }
display = display_override.unwrap_or(key)
```

`display_override` is absent when the first registered spelling already equals its canonical key; otherwise it stores the first spelling verbatim (for example `1.2.0` or `1.2+x`). This avoids storing the ordinary spelling twice while preserving aliases exactly. On an equivalent re-registration, update only `script`; keep the first display and ordinal. A get canonicalizes the query with the current pinned release and retrieves this single entry.

The key is equality-only. It trims leading zero runs as the existing parser already does, removes comparator-insignificant trailing `.0` pairs, encodes the period/alpha/beta separator markers injectively, preserves arbitrary-width digit runs, and omits Tcl 9 `+` suffix metadata because `CompareVersions` ignores it. Alpha and beta remain distinct. Keep Tcl 8.4 parser behavior unchanged, including its currently accepted prerelease spelling; C84 validation is a separate decision. Continue to retain the raw first spelling for display/error messages and the script.

### Adapter indices and costs

| Adapter | Index change | Register/get | Per-name candidate/list work |
| --- | --- | --- | --- |
| Standalone | Keep one global BTreeMap but key it by `(package_name, canonical_version_key)`; store the entry above. | `entry`/`get` is `O(log N)` over all registrations. No package-wide scan. Replacement changes just the script. | Use a name-prefix `BTreeMap::range` for that package (`O(log N + V)`), not `.keys().filter(...)` across all packages. `versions` sorts that package's borrowed entries by ordinal for display (`O(V log V)` only when the user asks). |
| VM | Keep the existing outer package map; change the inner map's key to canonical key and value to the entry above. `HashMap` keeps expected `O(1)` identity get/register; `BTreeMap` is a simpler deterministic `O(log V)` alternative. | Direct outer-name and inner-key get/entry; no all-package scan. | Candidate selection gets only the requested package's entries and passes their display spellings to the existing selector. `versions` orders the borrowed entries by ordinal (`O(V log V)` only on enumeration). |

`ordinal` is allocated only for a vacant canonical identity. Replacement does not consume an ordinal or move the slot. `package forget` removes the package's bucket / package-key range, so it removes ordinals with the entries; a later registration starts a fresh order. Do not add a separately owned `Vec<String>` listing each key: that would duplicate version keys. A `u64` ordinal in each entry is a small retained cost, and sorting transient references at enumeration is acceptable. The existing C79 test already constrains insertion/replacement/forget/re-register behavior.

For the standalone BTreeMap range, canonical keys are ASCII and nonempty; use a tuple lower bound `(name, "")` and an exclusive same-name upper bound containing a character above all canonical key bytes. Encapsulate the bound in one helper and test names with prefix relationships (`p`, `p2`) so the range cannot leak adjacent names. An alternative nested per-name map makes the range simpler but is a broader `PackageState` rewrite touching core preload, `package names`, `forget`, and lifecycle paths; it is unnecessary to get indexed version access.

## Release pin caveat

Identity is release-dependent: Tcl 9 ignores text after `+`, while Tcl 8 rejects `+` versions. Both interpreters expose a `set_runtime_version`/profile-repin API used by tests, and package state can survive a repin. The real command-line interpreter's pin is fixed, but silently storing a Tcl 9 key and querying it under Tcl 8 can alias an invalid stored spelling with a valid Tcl 8 version. Choose and test one of these before implementing:

1. Rebuild the canonical indexes on a release-pin change from stored first spellings, applying the new release parser. To preserve registration/replacement semantics across a rebuild, process entries by ordinal and merge newly equivalent entries by replacing the script but retaining the first spelling/ordinal.
2. Declare package-version indices pin-scoped and reset/recreate them with package state on repin (this changes current user package-state persistence and is broader).

Do not key by the release-specific canonical string and leave old keys untouched. The current C84-9.1 production runtime does not change its Tcl version in place; the repin behavior is an implementation/test seam, not evidence that C supports mixed-release package state.

## Acceptance and scale guards

1. Tcl 9.0.5: register `p 1.0 first`, then `p 1.0.0 second`; `package versions p` is exactly `1.0`; `package ifneeded p 1.0` and `package ifneeded p 1.0.0` both return `second`.
2. Register `p 1.2+x first`, then `p 1.2+y second`: Tcl 9 displays one `1.2+x` and both spellings query `second`. Tcl 8 rejects suffix spellings and leaves its index unchanged.
3. Register distinct `1.2a1` and `1.2b1`; both remain present and normal/exact require choose according to the shared release selector. Compare equivalent numeric forms with leading zeros and trailing `.0`; huge distinct integer components must not merge.
4. Register in C79's out-of-order matrix; `package versions` preserves registration order, replacement preserves its slot, forget empties it, re-register appends, and a provided-only package remains absent from the list. Candidate selection must still choose the shared stable/latest ranking, including prerelease cases.
5. Add a very long valid version spelling (for example thousands of leading zero digits plus a nonzero component) as a deterministic allocation/scale guard for key conversion; no timing assertion. Add many unrelated package names around a target fixture and retain source-level assertions/review that standalone uses BTreeMap `get`/`entry` and a package-prefix `range`, while VM uses outer/inner direct lookups. A timing test is not needed to prove the data-structure bounds.

Memory tradeoff: each distinct ifneeded version retains its existing script and a first-spelling display only when it differs from the canonical key, plus the canonical map key and an 8-byte ordinal. Typical already-canonical spellings can use the map key itself as their display spelling, avoiding a second stored version string. Each lookup/registration computes one temporary canonical key allocation (plus the parser's existing segment vector); no per-segment owned strings and no full package-key scan are added. Version enumeration allocates the Tcl list/result as it already must, plus a temporary `O(V)` reference/order vector to sort by ordinal.

This is a moderate change to standalone's package index and a local inner-map value/key change in the VM, not a shared owner-level rewrite of package storage. The only new cross-crate semantic API is the compact key primitive in `tcl-dialect`; both adapters keep lifecycle, callback, and loader policy locally owned.

## Pin mutation and release-independent keys

The pin is mutable in both embedders, and ordinary package state survives a pin change:

- `runtime/rust/src/interp.rs::Interp::set_runtime_version` is public and delegates to `set_dialect_profile` / `install_pin`. `install_pin` changes the runtime release and calls `PackageState::provide_core`; that method removes/re-adds only core names (and their ifneeded stubs), leaving user registrations in both package maps intact. There is no runtime-wide clear of user `provided` or `ifneeded` state.
- `rust/tcl-vm/src/interp.rs::Vm::set_runtime_version` is also public. Its `install_pin` comment explicitly says the VM does not support switching release *mid-execution*, so an idle embedding pin change is supported. It calls `provide_core_packages` to refresh core names without clearing user `package_ifneeded` state.
- Linked regression: `rust/tcl-vm/src/cmd_package.rs::package_commands_apply_the_pinned_plus_suffix_policy` registers Tcl 9 `p 1.2+platform` and an ifneeded `q 1.2+platform`, changes the populated VM to Tcl 8.6, then asserts `q`'s loader is not selected while `p`'s provided spelling remains. This is deliberate cross-pin state persistence, not merely two fresh interpreter fixtures.

One release-independent canonical key is not sufficient to preserve exact registration behavior across those repins. Numeric leading/trailing-zero and alpha/beta equivalence is stable across the supported releases, but Tcl 9's `+` suffixes introduce a different equivalence class: `1.2+x` equals `1.2` on Tcl 9 and is invalid syntax on Tcl 8.4–8.6. A universal key that strips `+` maps both spellings together; after repinning to Tcl 8, a valid `1.2` registration collides with a stale Tcl 9 `1.2+x` registration, while retaining only one script/display spelling cannot reproduce both release views. Retaining the first display plus current script is enough for a fixed pin, but not enough to reconstruct the other pin's index after equivalent registrations collapsed.

Therefore the implementation must either preserve more than one release-sensitive identity view/history (two regimes suffice for the suffix policy, with entries linked to one underlying script/order record), or explicitly change the repin contract by resetting/rebuilding package state. Resetting package state would break the current VM test and the adapters' existing state-persistence behavior. The simpler compatible choice is two lookup indices over shared entries: one canonical index for suffix-rejecting releases and one suffix-ignoring Tcl 9 index; per-entry script, first spelling/order, and replacement handling must be coherent across views. This costs a second map index and more update logic. If the project instead establishes that package registration is pin-scoped, that API contract must change first and tests must use fresh runtimes per pin.

### Repin history recommendation

No existing contract requires resurrecting a raw spelling or script that the active pin already collapsed as an equivalent registration. The linked VM repin test requires the retained Tcl 9 winner to remain present but become unselectable under Tcl 8.6; it does not ask to restore a Tcl 9 alias collision as a distinct Tcl 8 registration. Recommend keeping one winner per active identity, preserving first spelling/latest script/ordinal, and on repin deriving active identity from those retained winners only. An inactive suffix winner must not satisfy a Tcl 8 lookup; if a valid Tcl 8 base registration later occupies the same release-independent key, it should become the active winner with a fresh slot. Do not retain full registration history just to reconstruct a state the prior pin had already collapsed. This resolves the one-index question without promising parity for hypothetical alias resurrection across repeated pin changes; current tests/docs make no such promise.
