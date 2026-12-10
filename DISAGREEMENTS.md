# S16 disagreements

Unifying the head classifiers (S16, `crate::realm::HeadVerdict`) exposed places
where two copies answered the same question differently. Following the S16
rules, none is fixed on this branch:

- Where one shared answer could be kept without changing any diagnostic,
  fold, hover or completion result, the copies were merged.
- Otherwise each driver keeps its existing behaviour, and the difference is
  recorded below as a proposed follow-up issue.

The exceptions are D3, where the statement walk's existing rule was adopted
because it is the one tclsh agrees with, and D4 and D5, which were merged on
request, accepting the behaviour changes they describe.

Every repro was run on tclsh 8.4.20, 8.5.19, 8.6.18, 9.0.5 and 9.1.0
(`tmp/tcl*/unix/tclsh`). The analyser side was checked with `tcl opt` built
from this branch.

## D1. A head ending in a literal `::name`: statement versus substitution

- **Copies:**
  - The statement walk reads `HeadSpelling::of_statement`: a substituted head
    that ends in a literal `::name` is `QualifiedTail`, unless that command
    may rebind (#2864).
  - The embedded walk reads `HeadSpelling::of_command_word`: a recovered
    `CommandWord` carries no parts, so any substituted head is `Computed`.
- **Tcl:** both forms run the same command.

  ```tcl
  namespace eval ::lib {
      proc setdef {} { rename ::llength ::real_llength; proc ::llength {l} {return 99} }
  }
  set ns ::lib
  ${ns}::setdef
  puts [llength {a b c}]          ;# 99
  rename ::llength {}; rename ::real_llength ::llength
  set r [${ns}::setdef]
  puts [llength {a b c}]          ;# 99
  ```

  Every release prints `99 99`.
- **Analyser:**

  ```tcl
  set ns ""
  ${ns}::setdef                   ;# statement: `tcl opt` folds the next line to `set n 3`
  set n [llength {a b c}]
  ```

  With `set r [${ns}::setdef]` in place of the statement, nothing folds.
- **Kept:** both behaviours. Taking the statement walk's rule in the embedded
  walk would make it less conservative, and changes results.
- **Which is right:** the substitution's. `${ns}::name` reaches whatever
  `::X::name` the unknown handler or an autoload index supplies. The contract
  already calls this a gap of the statement rule.
- **Proposed follow-up:** "Statement and substitution heads ending in a literal
  `::name` classify differently". Decide one rule: carry word parts on
  `CommandWord`, or make the statement walk treat `QualifiedTail` as
  `Computed`. The second loses the constant head fold #2864 kept.

## D2. An empty recovered command

- **Copies:**
  - `apply_embedded_command_transition` returns early for a command with no
    words: an empty `[]` runs nothing.
  - `advance_source_order_for_command` treats the same input as a computed
    head and widens the whole binding domain.
- **Tcl:** `set x []` sets `x` to the empty string and runs no command, on
  every release.
- **Kept:** both. They share `HeadSpelling::of_command_word` and
  `ModuleCommandBindings::recovered_head`; the embedded walk keeps its
  early return.
- **Proposed follow-up:** "Source-order replay widens on an empty command
  substitution". It is over-conservative only; let it return early too.

## D3. Namespace qualification of unusual colon runs (adopted)

- **Copies:**
  - `realm::qualified_namespace` joined the words and trimmed every trailing
    colon.
  - `command_binding::qualified_namespace` normalised through
    `normalise_qualified_name`.
- **Tcl:** `namespace eval WORD {namespace current}`:

  | WORD | tclsh (every release) | realm (before) | binding lattice |
  |---|---|---|---|
  | `a::::b` | `::a::b` | `::a::::b` | `::a::b` |
  | `a:` | `::a:` | `::a` | `::a:` |
  | `y::` inside `::x` | `::x::y` | `::x::y` | `::x::y` |

- **Resolution:** one `realm::qualify_namespace` with the binding lattice's
  rule, which tclsh agrees with. It is pinned by
  `realm::qualification_tests`. The realm's answer changes only for these
  spellings, and no existing test covers them.
- **Proposed follow-up:** none.

## D4. The last computed-head and rebinding tests (merged, behaviour changed)

Merged without a change: the `irules_checks` copy gate reads
`ModuleCommandMutations::document_verdict`, and `interprocedural::transfer`'s
`callee` and taint's head collection read `HeadSpelling::of_text`.

Merged with a change:

- **`unwritten_instance_vars`** read the first argv token kind (`Var` or
  `Cmd`) and took a statement without tokens as computed. It now reads
  `HeadSpelling::of_statement`, so a tokenless or synthetic statement is its
  literal `command`, and `${ns}::x` is a qualified tail rather than computed.
  The run-time-name case stays silent (pinned in
  `computed_head_calls_that_may_write_by_data_abstain`):

  ```tcl
  oo::class create C {
      variable v
      method s {ns n} { ${ns}::set $n 1 }
      method get {} { return $v }
  }
  set o [C new]
  $o s "" [format %c 118]
  puts [$o get]
  ```

  tclsh 8.6.18, 9.0.5 and 9.1.0 print `1`; the analyser reports nothing.
- **`interprocedural::transfer`'s `rebinds_builtin`** (the callee test and
  `typed_heads_stand`) asked only about a shadowing `proc`, `rename` or alias
  and an unnameable subject. It now reads
  `builtin_verdict(.., ObservedBindings).trusted()`, which also distrusts a
  name in a namespace with an import the scan cannot enumerate.

**Gap found, not fixed.** `import_shadowed` asks about the namespace a name is
spelt in, not the one it is called from. A bare `incr` in `::a`, after an
import the scan cannot enumerate, is still trusted, though Tcl runs the
imported one:

```tcl
namespace eval ::ext { namespace export *; proc incr {args} { return shadowed } }
namespace eval ::a {
    namespace import ::ext::*
    proc user {} { set y 0; incr y; return $y }
}
puts [::a::user]
```

tclsh 8.4.20 to 9.1.0 print `0`: `incr y` ran `::ext::incr`.

- **Proposed follow-up:** "Ask ModuleCommandMutations::builtin_verdict about
  the calling namespace", with this repro under `package require ext` as the
  test.

## D5. `cfg_builder` asked about `unknown` before the ensemble rule (merged, behaviour changed)

`cfg_builder::head_is_unseen` marked a call unseen when
`may_dispatch_unresolved` held, before anything else. It now reads
`resolve_head`, which first answers `EnsembleImplementation` for an unbound
head the registry knows as an ensemble's implementation, and only then asks
about `unknown`. With a user `unknown` in the module, a direct call of
`::tcl::string::length` is now a seen builtin (pinned in
`an_ensemble_implementation_is_seen_beside_a_user_unknown`).

```tcl
proc unknown {args} { puts "unknown called: $args"; return 0 }
puts [::tcl::string::length hello]
```

| tclsh | output |
|---|---|
| 8.4.20 | `unknown called: ::tcl::string::length hello` then `0` |
| 8.5.19, 8.6.18, 9.0.5, 9.1.0 | `5` |

The new answer matches tclsh on every release: from 8.5 the call is a seen
builtin, and under `tcl8.4`, whose registry has no `::tcl::string::length`, it
stays an unseen call (both pinned in the same test). No follow-up is needed.
