# S16 disagreements

Unifying the head classifiers (S16, `crate::realm::HeadVerdict`) exposed places
where two copies answered the same question differently. Following the S16
rules, none is fixed on this branch:

- Where one shared answer could be kept without changing any diagnostic,
  fold, hover or completion result, the copies were merged.
- Otherwise each driver keeps its existing behaviour, and the difference is
  recorded below as a proposed follow-up issue.

The one exception is D3, where the statement walk's existing rule was adopted
because it is the one tclsh agrees with.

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

## D4. One computed-head test and one rebinding test, not merged

Merged since the first draft: the `irules_checks` copy gate reads
`ModuleCommandMutations::document_verdict` (a declared builtin is `Stubbed`),
and `interprocedural::transfer`'s `callee` and taint's head collection read
`HeadSpelling::of_text`. Both give the same answers as before.

Not merged:

- **`unwritten_instance_vars::statement_head_is_computed` (#2607)** reads the
  first argv token kind (`Var` or `Cmd`), and treats a statement without
  tokens as computed. `HeadSpelling::of_statement` reads a tokenless or
  synthetic statement as its literal `command`, and `${ns}::x` as a qualified
  tail. Switching would let clause 3 of the unwritten-instance-variable check
  consider statements it now skips.
- **`interprocedural::transfer`'s `rebinds_builtin(head)`** asks only about a
  shadowing `proc`, `rename` or alias and an unnameable subject.
  `builtin_verdict` also answers `Rebound` for a name a `namespace import`
  may shadow, so `!builtin_verdict(..).trusted()` would drop callees the
  summary records today.

- **Proposed follow-up:** "Route `unwritten_instance_vars` and the
  `interprocedural::transfer` rebinding test through HeadSpelling /
  HeadVerdict". Each needs a test of the `{*}$cmd`, `${ns}::x`, synthetic and
  imported-name cases first.

## D5. `cfg_builder` asks about `unknown` before the ensemble rule

`cfg_builder::head_is_unseen` marks a call unseen when
`may_dispatch_unresolved` holds, before anything else. `resolve_head` first
answers `EnsembleImplementation` for an unbound head that the registry knows
as an ensemble's implementation, and only then asks about `unknown`. With a
user `unknown` in the module, a direct call of `::tcl::string::length` is an
unseen call to the CFG but a trusted builtin to the resolver.

```tcl
proc unknown {args} { puts "unknown called: $args"; return 0 }
puts [::tcl::string::length hello]
```

| tclsh | output |
|---|---|
| 8.4.20 | `unknown called: ::tcl::string::length hello` then `0` |
| 8.5.19, 8.6.18, 9.0.5, 9.1.0 | `5` |

From 8.5 the resolver is right and the CFG is only conservative (it loses
precision, it reports nothing false). On 8.4 the command does not exist, so the
resolver's answer depends on the registry not knowing `::tcl::string::length`
as an 8.4 implementation. Both behaviours are kept; the shared prefix
(`head_target_is_unnameable`) is the only part merged.

- **Proposed follow-up:** "Let `head_is_unseen` read `resolve_head` for the
  head and keep only its code-running test", with an 8.4 test for the ensemble
  case first.
