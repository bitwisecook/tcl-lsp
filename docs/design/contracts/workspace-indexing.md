# Workspace and indexing contracts

What the workspace layer holds and what it guarantees: per-document state,
the global proc and class indexes, background scanning, and package
resolution. Cross-file navigation and workspace symbols are only as fresh and
as deterministic as this layer, so read it before changing what the index
stores or when it is rebuilt.

## What the index holds

`WorkspaceIndex` (`rust/tcl-ide-workspace/src/workspace_index.rs`) lifts a
*bounded* selection out of each document's `AnalysisResult`, chosen so every
entry has an identity another document can spell:

| Table | Holds | Bound |
|---|---|---|
| `procs` / `classes` | every `proc` / class definition | qualified name |
| `invocations` | every call site, with its ordered resolution candidates and its enclosing body span | — |
| `variables` | namespace- and global-scope variable declarations | **qualified name only** |
| `variable_refs` | occurrences written with a `::` qualifier | **qualified name only** |
| `namespace_refs` | every word naming a namespace, declaring or not | qualified name (rooted at record time) |
| `sources` / `package_requires` / `command_links` / `glob_imports` / `namespace_exports` | the cross-file graph edges | — |
| `defined_symbols` | registry symbol-definer definitions — `tcltest` test cases / constraints / match modes, iRules `when EVENT` handlers | qualified name |

`glob_imports` and `namespace_exports` each carry their document **and their
byte offset within it**, because a `namespace import` binds the names its
source namespace exported *at the import site*, not in the workspace's final
export state (issue #1027). Offsets order events only *within* one document:
which of two files loads first is not a static fact, so an export in a
different file from the import is treated as unordered — its pattern still
counts, and a `-clear` it carries revokes nothing. Both this tier and the
same-document resolver in `definition.rs` decide through the one shared
function `tcl_lsp_core::namespace_import::exported_at_import_site`, so they
cannot disagree about what an import site sees.

Ordering within a document is **not** a plain offset comparison. A
`glob_imports` row also stores the innermost proc/class body containing the
import (`enclosing_body`), so the tier applies
`tcl_diagnostics::analyser::indirection::in_effect_within` — the same rule
`in_effect` applies same-file: an import inside a body observes every
*top-level* statement of its own file, wherever written, because the whole
file loads before any body runs, while a statement of that same body stays
ordered by offset.

The gate is not limited to glob imports.  An **exact** `namespace import
::src::p` installs nothing at all when `p` is not exported at that point, so
the `command_links` row it produces carries an `import_gate` and is only
*live* while the snapshot admits it.  Liveness is a function of the whole
index — the export usually lives in another document — so it is a lazily-built
whole-index derived view (rule 5 below), rebuilt per `generation()` and read
through `WorkspaceIndex::live_command_links`.  Deciding it when the link is
created would freeze a cross-document answer that goes stale as soon as the
exporting file is edited.  `interp alias` / `rename` links, and imports merely
*conjectured* from a tcllib `<NS>::import <ALIAS>` wrapper, carry no gate.

The edge also has a **lifecycle** after it is installed (issue #1103), so the
tier indexes its removals beside the exports: `namespace_forgets` (one row per
`namespace forget` pattern, carrying the qualified pattern's source namespace
or `None` for the simple form) and `command_deletions` (a *destroying* `rename
OLD {}` / `interp alias {} NAME {}` — a plain rename is not one, because the
alias holds the command object and survives it).  `glob_imports` and the exact
form's `import_gate` both carry `forced`, so a non-`-force` import onto a name
the target namespace already **defines** installs nothing, while a `-force` one
replaces it.  `WorkspaceIndex::resolve_wildcard_import_for_binding` therefore takes a
`CallSite` (the calling document plus the call's own offset): removals are a
question about the *call*, not the import, and the same shared decision
function the same-document resolver uses
(`tcl_lsp_core::namespace_import::alias_live_at`) answers it for both tiers.

That decision function gates **installs as well as removals** (issue #1104
item 1): a bare call written before its own `namespace import` reaches nothing
(oracle: first call `invalid command name`, post-import call works), so an
install that has not run at the query point does not count.

Ordering is the **workspace run order**
(`tcl_lsp_core::source_graph::RunOrder`, issues #1104 item 3 and #1279).  A
byte offset in the importing file and one in the calling file are unrelated
numbers — compare them and a `namespace forget` in the caller revokes a
cross-file import purely because its local offset is larger — so two events in
different documents are ordered only where a `source` path proves it.  Sourcing a file inlines its whole body at the
`source` statement's position, so the DFS of the `source` forest *is* the run
order: each point is lifted to its root-ward path of `source`-statement
offsets, and the deepest document the two paths share is where the ordinary
single-document rule applies.  The index builds the order once per
`generation()` from the host's resolver (`WorkspaceIndex::set_source_resolver`;
the index holds no URI ↔ path mapping of its own) over **literal** `source`
targets only.

A **`package require`** contributes a second kind of edge
(`WorkspaceIndex::package_run_edges`, issue #1279), and needs no resolver: it
names its provider through the index's own `package provide` records.  Its
edge is *one-sided* — a require that returns has left the package loaded, but
a require of an already-loaded package evaluates nothing, so it bounds the
provider's position from above rather than pinning it.  `RunEdgeKind` carries
that through the same projection and `RunOrder::trusted` reads off the half of
each comparison the bound survives: "the provider has already run" is a fact
from the require onwards, "it has not run yet" never is.  No edge at all for a
package two indexed documents provide (`auto_path` order decides which wins),
for one this workspace registers a `package ifneeded` script for (the script
is what runs), or for a conditional or non-literal require.

The relation answers `None` — incomparable — for two documents in different
trees, for a file reachable from two different `source` sites or on a cycle
(Tcl tolerates re-sourcing, and a doubly-entered file has no unique position),
for a computed `source $dir/x.tcl` **whose `$dir` the shared path evaluator
cannot fold** (the index carries each document's raw path-constant write
facts — `WorkspaceIndex::path_constant_assignments`, top-level `set`s plus
`variable`/`set` writes inside literal `namespace eval` bodies — and hands
them to the host's resolver, so both the chained `set dir …; set sourceDir
[file join $dir src]; source [file join $sourceDir x.tcl]` idiom and the
namespace-variable `namespace eval ::snit:: { variable library [file dirname
[info script]] }; source [file join $::snit::library main1.tcl]` idiom *do*
resolve and rank), and for a host that installs no resolver.  Cross-file
constants extend the same fact one hop further (issue #1368):
`WorkspaceIndex::imported_constants` computes, per document, the values its
source-graph ancestors establish before it runs — position-gated at each
parent's `source` statement, agreed across every route that reaches the
reader, and iterated with the edge set in whole rounds so a shipped edge is
always consistent with the shipped import map (a non-converging workspace
ships no imports rather than a map its own edges contradict).  The host
installs a `ConstantFolder` alongside the `SourceResolver` so the index can
compute what one document provides to those it sources.
`None` folds to "abstain toward answering" in both decision functions: an
unrankable install counts, an unrankable removal revokes nothing, so a
workspace with no resolvable `source` edge loses nothing to the order.

Within one document the comparison is `in_effect_within` on **both** sides
too, which is why `CallSite` carries the call's own `enclosing_body` span and
`invocations` rows store one.  A plain offset test is wrong in both
directions: it leaves a body-local call resolving through a top-level
`namespace forget` written before it, and it drops the alias of every proc
body that calls a name its own file imports further down — the ordinary shape
of a library module (tcllib's `modules/uev/uevent.tcl` writes its procs first
and its `namespace import`s last).  The column is built with one stack sweep over each document's body
spans and call offsets rather than one `innermost_definition_body_span` per
row, so the cost is `O((P + I) log (P + I))` per document instead of the
`O(procs × invocations)` that kept the fact out of the index.

Two further points are deliberate.  A removal the order cannot rank against
the install revokes nothing, the same rule the `-clear` tombstones follow.  And
**destroying** the source command is not treated as a slot event on a timeline
at all — the command object is gone workspace-wide — so it revokes wherever it
is written.

Both decision functions are **latest-wins folds over a partial order**, not
over a `u32` maximum: two events the gate admits still have to be ranked
against each other, and a partial order has no `max`.  A pattern survives
unless some tombstone is known to have run after it; an install survives unless
some removal is.  "Known to have run after" is `has_run(a, b) == Some(false)` —
the *same* relation the gate uses, so the gate and the ranking cannot mean
different things.  One consequence needs no `source` edge at all: two events
written in one *foreign* file are ranked against each other (a file's
statements run consecutively), so a `namespace export p` followed by a
`namespace export -clear` there revokes rather than being called "unordered".

The **exact**-import link tier runs the same decision function with no call
site (`WildcardImportIndex::link_alias_live`, issue #1116 finding 2): the
question a link answers is "does this alias exist for navigation", so it reads
the state after the document completes normally, as tclsh leaves it after
`source`. A removal counts as having run when its document's end is admitted
and it is a straight-line position before that end
([import-order-source-graph.md §8.1](../analysis/import-order-source-graph.md));
where the end is withheld, or the removal sits in a deferred body or a
branch, it does not, and the link stays live. The ordering that remains is the
removal's position relative to the *import* — a forget or a redefinition of
the imported name in the import's own document revokes the link when written
after it, one before it is undone by the import, and one in another document
revokes nothing.

The import **conflict** rule is one function over both tables
(`WildcardImportIndex::conflicting_alias_at`).  Tcl installs one alias per
name; whether the import that installed it was spelled as a glob or as an
exact pattern is a fact about the source text, not about the command table, so
an earlier import of either spelling makes a later non-`-force` import of the
other install nothing; asking each side only about its own kind would make the
rule directional.  A same-source re-import is a silent no-op,
never a conflict, and two imports in different documents conflict only where
the `source` order ranks one strictly before the other (issue #1116 item 6).

"Earlier" is **load order**, not byte offset
(`tcl_lsp_core::namespace_import::load_order`, shared with the same-document
tier's slot-log fold): a load-level statement runs before every body of its
file however far below it is written, a body-local one never counts as having
run at load level, and within one tier the key degenerates to the offset
comparison it replaces.  Across documents it is the same key read at the two
sites' deepest common document (`RunOrder::cmp_run`).  A raw offset test let a body-local import install over
a top-level one written after it — oracle (8.6.14 / 9.0.4): with `proc p {}
{namespace import ::B::x}` in `::dst` followed by a top-level `namespace import
::A::*`, `namespace origin ::dst::x` is `::A::x` and `::dst::p` raises `can't
import command "x": already exists`.  This is deliberately *not*
`in_effect_within`, the primitive the lifecycle checks use: that one counts an
event in a body that may never run, which is the safe direction for a removal
and the unsafe one for a conflict — it would make both imports above cancel
each other and the name resolve nowhere.

A pattern rooted at the global namespace (`namespace import ::p`,
`namespace import ::*`) splits to an *empty* source namespace.  That is `::`,
the same spelling a global-level `namespace export` record carries, and it is
gated like any other — reading it as "no source" and skipping the gate is the
mistake to avoid (oracle: an unexported global command makes the import a
silent no-op).

Resolution follows **import chains**: when the hop's source namespace does not
itself define the name, the walk continues from there, bounded by
`tcl_diagnostics::analyser::indirection::MAX_COMMAND_NAME_HOPS`, so `::A`
importing `::B::*` where `::B` imported `::C::*` resolves to `::C::p` instead
of abstaining.

The variable tables are deliberately narrower than the proc/class ones.  A
namespace variable has one cell in one namespace, so `$::ns::v` in any
document names the same thing as `variable v` inside `namespace eval ns`,
wherever the two are written.  An **unqualified** `$v` does not: it names
whatever the local scope chain supplies, which is a per-document question
with no statically-sound cross-file answer.  Proc locals are therefore not
indexed at all, and an unqualified occurrence never consults the index —
widening it would be a guess, not a resolution.

The `variable_refs` rows come from `qualified_var_refs`, which the analyser
(`tcl_diagnostics::analyser::QualifiedVarRef`) records whether or not the named
cell resolves in the recording document: the cross-file case is precisely
the one where it does not.

### The namespace tier

`namespace_refs` (issue #1088) holds one row per word the registry marks
`ArgRole::NamespaceName`: the `namespace eval` target that **declares** a
namespace (`declares: true`, from `Traits::DECLARES_NAMESPACE`) and every
other spelling of it — `namespace children`, `exists`, `delete`, `parent`,
`upvar`, `inscope`.  One table rather than two, because a namespace's
declaring site *is* one of its spellings: it is both what go-to-definition
answers with and a word find-references reports.

This tier needs **no** qualified-only bound, unlike the variable one.  A
namespace word roots against the command-resolution namespace in force where
it is written, and that is a lexical fact the recording document already
knows, so `tcl_diagnostics::analyser::NamespaceRef` stores the rooted name and
every indexed row names one namespace absolutely.  Two consequences the
providers rely on: a relative `inner` inside `namespace eval ::outer` is
indexed as `::outer::inner` and matches a sibling document's
`::outer::inner` exactly; and the index never has to re-derive the rooting
rule, so it cannot disagree with the same-document resolver
(`tcl_lsp_core::namespace_symbol::namespace_cell_at`, the single entry point
definition, hover, and references all answer through).

Two shapes are deliberately absent.  A **computed** target (`namespace eval
$ns { … }`) names no static namespace and is recorded nowhere.  A namespace
that exists only as an implicit **parent** — `namespace eval ::p::q::r {}`
really does create `::p` and `::p::q` on tclsh 9.0.4 and 8.6.16 alike — has
no declaring row, because its name is written nowhere; definition abstains
rather than pointing into the middle of another namespace's name word.

`observable_namespaces` (the discriminator between "this namespace does not
export the name" and "this namespace is not in the workspace at all", which
gates `live_command_links`) reads the declaring rows as a fourth source,
alongside proc/class owners and `namespace_exports`.  A `namespace eval ::ns
{ namespace import ::other::* }` block declaring no proc, class, or export
of its own *is* a namespace the workspace can see.

Both halves of a namespace query are a **union**, not a fallback: the
request's own analysis supplies the local sites and the index supplies every
other document's, deduplicated by `(uri, span)`.  Returning as soon as the
in-document provider answers, or excluding the request's own URI from the
index lookup, reports only the local half of a namespace reopened in two
files, and every declaring block is a target.  Reading the
local half from the analysis rather than the index is deliberate: a document
that is unindexed, or has been edited since it was indexed, still answers.
Hover counts the same merged set and states how many documents it counted, so
it cannot say "1 block" while go-to-definition offers three.

A namespace-name position is also **definitive** in the server, not just in
the providers: the query is answered by one branch taken before every other
tier.  An empty answer must not reach the proc/class tiers: the workspace-resolved
reference and rename branches below them would answer a namespace query with a
same-spelled *proc*.

### The variable tier's rename half

Go-to-definition, hover, and find-references answer a namespace variable
*from the index alone* — an exact qualified-name match, no other document
read.  **Rename cannot**, and the difference is contractual, not an
optimisation gap: the index deliberately holds only namespace-scoped
declarations and qualified occurrences, while a rename must also rewrite the
`variable v` / `global v` / `namespace upvar` **aliases** inside proc and
method bodies and every unqualified `$v` they enable.  Those are proc-scope
bindings — a per-document identity, so by rule 4 above they do not belong in
the index — but they name the very same cell, and leaving them behind breaks
the program.

So the rename tier uses the index only to pick *which documents to visit*,
then re-analyses each and computes its share with
`tcl_lsp_core::rename::namespace_variable_rename_edits`, which reads
`VarDef::link_target` for the alias union.  Four candidate sources, and all
four are load-bearing — no one of them subsumes another:

| source | catches |
| --- | --- |
| `variable_definitions_qualified` | the documents declaring the cell |
| `variable_refs_of` | the documents naming it qualified (`$::ns::v`) |
| `documents_in_namespace` | an unqualified alias written *inside* `::ns` (`namespace eval ns { proc p {} { variable v; … } }`) — proc-scope, so not indexed itself, but its enclosing proc is |
| `documents_aliasing_variable` | an alias written from *any other* namespace (a global `proc p {} { namespace upvar ::ns v local; … }`) — which declares nothing in `::ns` and writes no qualified occurrence, so all three of the above miss it |

That last table is the one exception to rule 4's "proc locals are not
indexed", and it is not really an exception: what is recorded is the
**qualified cell** the alias names — as spellable from another document as a
declaration is — never the local spelling, which stays a per-document
question.  It exists because coverage has to be *provable*: without it a
rename moves the declaration and the alias is left bound to a variable that
no longer exists (tclsh 9.0.4 / 8.6.16 alike: `can't read "local": no such
variable`).

Two shapes refuse the rename outright rather than emit an edit set that
silently misses something:

- a candidate document that **computes a variable name** (`set $n 1`,
  `variable $n`) — `tcl_lsp_core::rename_safety::namespace_variable_rename_hazard`;
- any document that **aliases a computed cell** (`namespace upvar $ns v
  local`) which could be this one — `documents_with_ambiguous_alias_of`.
  A computed cell names no fixed variable, so it can be neither found by a
  candidate scan nor rewritten.  The match stays narrow: whichever half of
  the cell is still written literally must agree with the cell being renamed.

`workspace/symbol` is answered from here too (`symbols_matching`, issue
#1156), which is why a class record carries its methods' `name_span`s and its
`constructor_spans`, and why `defined_symbols` exists: the picker must be able
to locate a member in a file the editor never opened.  Cross-file *dispatch*
needs none of those spans; they are carried for the picker alone.

The first workspace-symbol request waits for the initial folder scan to finish,
including package discovery and publication of the index. The wait is cancellable
and does not occupy a request admission slot. Startup failure and shutdown wake
waiting requests with an error rather than an apparently complete empty result.
Later requests also wait for an in-flight folder scan before reading the index.

## How the tables are stored

The tables are held **per document** (`DocumentRecords`, one slot per URI)
and exposed as workspace-wide iterators that chain the slots in slot order —
`procs()`, `classes()`, `invocations()` and the rest return an
`impl Iterator`, not a slice.  That is what makes `remove_document` cost the
removed document's own rows rather than a pass over the whole workspace
(issue #1149).  Flat workspace-wide vectors would make a removal fourteen
`Vec::retain` passes with a `String` compare per element, over tables holding
one row per call site and per qualified variable occurrence — 10⁵–10⁶ rows on
tcllib — and the server re-indexes a document on every diagnostics publish.

A removal clears the document's slot and returns it to a LIFO free list, so
the remove-then-add of a publish hands the document straight back the slot it
just gave up: its position in the workspace-wide order is stable across a
re-index, and the slot vector stays bounded by the workspace's peak document
count.  Adding the **same** URI twice without an intervening removal
accumulates (it does not replace): the source-rehoming pass indexes one
analysis per source-site namespace, and those views are several runtime
identities of one physical file.

`publish_diagnostics_result` holds the `documents` lock across its
`replace_document`, behind `is_current`. For disk publication, the server
classifies candidates under `documents` and releases that lock before calling
`tcl_lsp_documents::disk_publication::apply_disk_publication`. The disk and
live publication gates still serialize commits. One current path lease spans
the source map and project updates, the index changes, and retirement of the
affected source-site seeds.

The two live *seed* publishers — `publish_open_index_if_current` on `didOpen`
and `publish_live_index_if_current` on `didChange` — release the
`documents` lock before the index write. Holding it while an index reader drains
deadlocks the open path. They take the index lock alone, keep the revision
`replace_document_with_revision` returns, re-check currency under `documents`,
and on a miss undo themselves with `remove_document_if_revision`.  The compare-and-remove is what makes an
obsolete seed retract *its own* records and never a newer writer's
replacement of the same URI.  A seed fills the slot until the diagnostics
worker refines it.

Replacement keeps the document's slot, its table allocations, and its
workspace order.  It is intentionally distinct from remove + add: a temporary
missing-definition state loses the information needed to recognise a
body-only edit as incremental.

## Derived views and their invalidation

`WorkspaceIndex::generation()` is bumped by `add_document`, `replace_document`,
and `remove_document`.  A whole-index derived view belongs *on the index*,
built lazily and invalidated by the mutation hook, rather than rebuilt per
request by its consumer — the workspace command-name set the cross-file
unknown-command pass consults
(`WorkspaceIndex::command_names`) is the reference example: ~20 000 names on a
400-file / 10 000-proc workspace, ~7 ms to build, ~120 ns to serve from the
cache.

The rule is a single type, `Derived<T>`, rather than one hand-rolled
`OnceLock` + reset per view (issue #1105).  Every view uses it:
`command_names`, the `command_links` liveness mask, the two
`defined_command_names` readings (with and without the names links
introduce — a consumer wants exactly one, since folding link names into the
direct set would let rename rewrite a call that merely spells an imported
name), the `command_link_map`, and the export snapshot.  The cost is why:
`follow_import_chain` asks `workspace_command_exists` once per candidate per
hop, and on the same 400-file / 10 000-proc workspace 10 000 existence checks
take **870 µs** cached against **7.87 s** rebuilt per call.

The settled-target reverse index is deliberately more selective (issue #1319).
It holds one contribution per document and a target-indexed `BTreeSet` of
`(document slot, invocation index)` pairs.  After an edit inside a proc body,
the server removes that document's old contribution and re-settles only its
new call sites; a lookup for a common command does not scan every caller or
regroup the workspace.  The insertion/removal structure keeps source order
stable without a linear pass over that command's callers.

This shortcut is valid only while the complete **settlement dependency
surface** is unchanged: dialect, proc/class definitions, namespace declarations,
`source` and package-order rows, command links, wildcard imports, export and
forget events, and command deletions.  `SettlementDependencies` compares those
records exactly, rather than by a lossy hash.  A change to any of them can
alter another document's resolution (for example, deleting `::helper` or
unexporting a wildcard-imported name), so it deliberately clears the reverse
index and re-settles all documents on the next query.  Invocation rows are not
part of that surface: changing them can affect only their own document.

The tests prove both sides: a changed call body replaces exactly one document's
contribution, while a cross-file definition or export change re-settles every
document and removes the stale answer.  This is the before/after performance
contract: the ordinary body-only edit changes the next references lookup from
one whole-workspace settlement to one document settlement; an edit that can
change another file's answer retains the necessary whole-workspace cost.

## Decision rules / contracts

1. Document-state updates must preserve cache correctness across edits/errors.
2. Workspace index queries should tolerate partial/stale files conservatively.
3. Scanner and package resolver changes require cross-file navigation regression checks.
4. A new index table must carry a *cross-document identity*, not a
   per-document one; if a symbol kind only has meaning inside its own file,
   it does not belong here.
5. Any whole-index derived view lives on the index, built lazily and dropped
   by the same mutation hook that bumps `generation()`. The settled-target
   index is the narrow exception: it is a per-document reverse index, and it
   retains only contributions proven independent of the edit.
6. The extensions the background scan indexes, the
   `workspace/didChangeWatchedFiles` registration, and the `willRename` /
   `didRename` filter all come from the one `TCL_SOURCE_EXTENSIONS` list —
   a file the scan indexes but the watcher ignores goes stale on the next
   external edit.
7. **Nothing in the scan or the package database reads `std::fs` directly.**
   Both walk the server's closed-file store
   (`tcl_source_store::SourceStore` — `NativeStore` is a literal `std::fs`
   delegation, a browser worker supplies a host-filled `MemoryStore`), so a
   host that hands the server bytes gets the same index and the same package
   database it would get from a real tree. `scan_path` / `scan_tree` remain as
   `NativeStore` wrappers over `scan_path_in` / `scan_tree_in` for native
   callers. See
   [lsp-source-store.md](lsp-source-store.md). Native `tclIndex` surveys
   run up to two independent Tcl-release analyses concurrently. Each retains
   its own grammar and naming policy; results are installed in release order,
   while the caller owns the rescan memo and rechecks file existence. WASM and
   failed worker creation use serial surveys.
8. The scan's file budget is a **setting**, not a constant.
   `tclLsp.workspaceScan.maxFiles` (INI `[workspaceScan] max_files`,
   default `WORKSPACE_SCAN_FILE_CAP` = 2000) bounds
   `collect_tcl_files` across every root, so a workspace larger than the
   budget is only partly indexed — deliberately, to bound start-up, and
   raisable by the user whose tree is bigger than it (issue #2021).  It is
   session-scoped (one scan serves every folder) and changing it re-runs the
   scan through the same `apply_global_config` rescan path a `libraryPaths`
   change uses.  Open documents are indexed regardless of it.
9. Search-path and package facts follow real Tcl arity and version rules, not
   convenient approximations. `set auto_path` assigns a **list** (each element
   one directory, a braced element with spaces still one) while `lappend`
   appends one directory per argument word; path arithmetic runs in Tcl's
   slash form so a native Windows `[info script]` resolves against its own
   directory; and a `package require NAME VERSION` selects the highest release
   satisfying `package vsatisfies`, not whichever was discovered first.

10. A closed-file workspace scan binds dialect selection and per-file
    `auto_path` contributions to the analyser-input epoch captured after
    asynchronous package discovery. Document overrides, session overrides and
    the explicit `setDialect` default setter advance that epoch when their
    selected value changes; folder dialect overrides are initialized before
    the first scan. Each row retains the epoch and class-factory generation it
    analysed with, and those exact generations must still be current at index
    and package-resolver publication; the final inventory receipt joins the
    same factory generation captured for that scan. A stale or unavailable row
    contributes neither a resolver path nor a complete source-inventory receipt. The final
    resolver and inventory joins use nonblocking config/factory checks after
    taking their publication lock, so an in-flight writer makes the scan
    incomplete instead of waiting in a lock cycle. Ordinary open-document skips
    and candidates confirmed absent from the source store are distinct
    intentional skips. Each candidate resolves to an available row, an open or
    confirmed-absent skip, or an unavailable result. Stale inputs, a busy
    final config/factory gate, an unrepresentable candidate path, or another
    unproven omission marks coverage incomplete for that scan. An unavailable
    analysis seed may retain its typed index row, but it cannot prove absence.
    A later stable generation check cannot renew an incomplete receipt, and an
    incomplete scan cannot replace the package resolver with a partial candidate
    set.

## File-path anchors

- `rust/tcl-ide-workspace/src/workspace_index.rs`
- `rust/tcl-ide-workspace/src/package_resolver.rs`
- `rust/tcl-lsp-core/src/vfs.rs` (`SourceStore`, `NativeStore`, `MemoryStore`)
- `rust/tcl-lsp-server/src/lib.rs` (`scan_workspace_folders`,
  `build_package_db_and_candidates`, `collect_tcl_files`,
  `is_tcl_source` / `TCL_SOURCE_EXTENSIONS`, `build_package_resolver`,
  `extend_resolver_with_document_auto_paths`, `ensure_library_indexed`)
- `rust/tcl-diagnostics/src/analyser/scope.rs` (`namespace_variables`,
  `attach_qualified_var_references`)
- `rust/tcl-lsp-core/src/rename.rs` (`namespace_variable_rename_edits`)
- `rust/tcl-lsp-core/src/rename_safety.rs`
  (`namespace_variable_rename_hazard`)

## Failure modes

- Proc index stale after rename/move causing wrong definition targets.
- Background scanner missing updates under burst edits.
- Package resolution false negatives masking available APIs.
- A derived whole-index view rebuilt per request, turning a cheap
  cross-file check into a per-keystroke walk of every indexed symbol.

## Test anchors

- `rust/tcl-ide-workspace/src/workspace_index.rs` (`mod tests`)
- `rust/tcl-lsp-server/tests/e2e/issue923_crossdoc.rs`
- `rust/tcl-lsp-server/tests/e2e/issue1088_namespace_symbols.rs` (the
  namespace tier, single-file and cross-file)
- `rust/tcl-lsp-server/tests/e2e/rename_safety.rs` (the variable tier's
  rename half: TP cross-document, TP out-of-namespace alias, FN-guard
  proc-local alias, TN sibling namespace, FP-guard computed variable name,
  FP-guard computed alias cell, FN-guard computed alias of another cell)
- `rust/tcl-lsp-server/tests/e2e/issue923_class_refs.rs`
- `rust/tcl-lsp-server/src/lib.rs` unit tests
  (`workspace_scan_publishes_under_unchanged_closed_document_override`,
  `workspace_scan_omits_closed_row_after_document_override_changes`,
  `workspace_scan_rejects_rows_after_default_or_session_dialect_changes`,
  `workspace_scan_rejects_rows_after_factory_generation_changes`,
  `workspace_scan_resolver_publication_requires_current_inputs`,
  `watcher_and_rename_globs_cover_every_indexed_extension`,
  `document_auto_path_mutation_feeds_the_package_database`,
  `set_auto_path_puts_every_list_element_on_the_search_path`,
  `a_versioned_require_indexes_the_release_it_asks_for`)
- `rust/tcl-ide-workspace/src/workspace_index.rs`
  (`command_names_are_cached_until_the_index_changes`)
- `rust/tcl-diagnostics/src/auto_path_eval.rs` (`mod tests`)

## Discoverability

- [Design doc index](../README.md)
- [LSP feature providers](lsp-feature-providers.md)
- [package loading](package-loading.md)
- [workspace index persistence](../rust/workspace-index-persistence.md) —
  carrying this index across server restarts

## Workspace symbol source projection

Logical `workspace/symbol` candidates retain a distinct readonly source owner
alongside their display row. It binds the actual target URI, complete indexed
source image, lexer configuration, selected Registry semantic key, advice mode,
byte span and document-index revision. A label or qualified-name string is
never used to recreate this owner. Cross-document effective-member candidates
retain the source context of the arrival document that owns their name span.

The server maps a Logical span only when the captured source image equals the
source snapshot read for that URI, the candidate span agrees with the owner, the
index still reports the captured document revision, and the selected
`DocumentPathAdmission` remains current through synchronous range projection.
Open-document snapshots are also checked against the live document revision,
raw source bytes, dialect and any retained provider admission at that final
boundary. Host-reported file rows require that admission; in-memory URI rows and
the Native provider retain their independent document and index checks.
A missing Logical source owner, changed URI mapping, changed open document or
changed indexed revision leaves the candidate unavailable instead of applying
its old span to different bytes.

Closed-source reads retain the selected saved bytes and actual decoder report
before source normalisation. Final input, document and index checks select the
rows that remain available; only those rows contribute saved images to the
joint provider lease. A row already withdrawn by these checks cannot suppress
an independently current row merely because its saved bytes also changed.

The provider authenticates every selected mapping and saved image through one
bounded synchronous publication. `MemoryStore` holds mappings and byte contents
through that callback. Native/WASI reobserve the expected bytes immediately
before it; they do not exclude external filesystem writers. If a selected
saved image changed without an index or input update that withdrew its row,
the joint lease refuses the whole answer. It does not publish a partial answer
based on a separate, racy byte check. The next query captures sources again.

Native declaration rows keep their existing `OriginalIndexedSourceLocation`
validation against the actual current analysis. The Logical owner supports only
readonly report-location projection: it establishes no Native identity, lookup,
execution, complete-workspace absence or source-edit authority.
## Conditional namespace statement-horizon reports

`WorkspaceIndex::conditional_namespace_import_advice` separately retains actual
indexed source images/full inputs/Realms, original import/export/forget operands,
source order and index revision. Its selected target is an independently held
source publication matched through the actual final import pattern, not a
report-name lookup. The existing temporal fold kernel is reused with a private
source-horizon purpose; `modeled_source_exclusion`, Native export oracles,
ordinary settlement and binding/edit folds retain their stronger purpose. The
only order `modeled_source_exclusion` admits from source navigation is the
same-document straight-line sequence of
[import-order-source-graph.md §8.1](../analysis/import-order-source-graph.md),
for folds with a query point and, through the admitted document end, for the
unpositioned link fold.

A written query uses its genuine source statement. The legacy report-only
`u32::MAX` query spelling declares an end-of-document source horizon using the
retained image extent; it does not issue an original command, enter a body or
claim root completion. An unknown foreign query remains unplaced. Deferred or
sibling bodies cannot donate root-horizon effects. Actual original forget
patterns use the shared selected Native glob purposes and decline unsupported
policy/context; raw lifecycle labels cannot retire source candidates. Missing
operation evidence, uncertain chronology and unknown alternatives remain debt.

`resolve_wildcard_import` is now only the explicit legacy compatibility
presentation of that sealed advice. Its positive is conditional source navigation;
its empty projection is neither complete candidate inventory nor live-slot
absence. The preceding historical install/liveness explanation describes the
strong modeled fold, exposed as `resolve_wildcard_import_for_binding`; it does
not turn a source graph into interpreter chronology.

Server readonly fallback retains the typed advice until its current index,
source/configuration/publication and original provider leases agree. The existing
readonly source preflight/currentness kernel is shared without recomputing full
analysis just to validate currency. Unavailable advice is terminal and cannot
fall through as an autoload miss. Both actual cross-document rename paths,
prepare-rename and edit preflight explicitly retain Binding purpose; internal
settlement continues to use its independent private strong index. The source
report supplies no Native identity, installed alias, completed namespace effect,
absence, execution or edit permission. Additional source lifecycle/body-replacement
coverage remains unrepresented rather than inferred from raw labels.


Readonly hover retains the conditional selection disposition through its own
second legacy autoload tier. Both an empty conditional report and a conditional
candidate whose current owner cannot supply hover text terminate without a new
autoload donor. Ordinary genuine misses retain their existing library lookup;
Binding callers cannot receive either conditional selection variant.

### Workspace symbol interpretation ownership

An indexed original location retains its actual declaration interpretation.
A fresh standalone source analysis cannot replace an inherited source origin,
even when its URI, text, Registry and scanner configuration agree. The existing
exact physical or Logical source-fact validation route remains authoritative
when it already succeeds. Otherwise a source-view symbol requires exactly one
actual indexed published interpretation whose unchanged `validated_span` API
accepts the original fact. Missing or ambiguous interpreted ownership supplies
no standalone, Registry-label or workspace-presence fallback.

The final symbol transaction rejoins the retained producer, every ancestor,
physical publication, complete input/configuration, table membership and index
membership before rendering. Rehoming/table/index guards stay held through the
same joint provider lease and projection. Only final current row ordinals add
interpretation/ancestor admissions and saved images to that lease, so a retired
interpretation cannot withdraw an independent current physical row. Closed
owners contribute their originally captured publication bytes and read admission;
new equal-normalized reads cannot renew an old interpretation. Open owners keep
their genuine live-publication and mapping guards. Missing captured closed-byte
proof remains unavailable. These source-only facts establish no Native dispatch,
entered frame, completed world, Normal completion or edit permission.
