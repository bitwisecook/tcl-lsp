# naming.source.original-compiler-descendant-proof-reuse

Kind: `implementation-contract`

## Problem statement

Repeated original compiler descendant name-effect inquiries can reparse the same retained regions. A shared result is invalid if it crosses source origin, lookup world, compiler context or external native currency.

## Question

How can repeated original compile-time descendant name-effect inquiries share a completed proof without mixing source origin, immutable lookup world or compiler context, or granting execution/frame/admission?

## Conclusion

SourceCompilerNameEffectsCache belongs to one immutable source lookup snapshot. preserves_visits reuses completed true/false descendant results only when the supplied state is that exact snapshot table and, under a physical Native entry, any literal pool receipt is still current. A stale receipt never becomes current again, so a proof made under a current receipt holds while that receipt stays current. The key retains full SourceImage/channel/span/configuration, SourceOriginId, original namespace, Registry semantic key, invocation realm and NativeCompilationContext; immutable snapshot baseline supplies its selected dialect/profile, lookup/entry and observer world. Each descendant region retains original preparation visits and current callback/effect barriers. Detached snapshot Clone and join reset the derived memo; its population is excluded from semantic Eq/Hash. Missing/changed literal, actual state, compiler context, source or unknown lookup cannot borrow an older proof. Iterative descendant traversal keeps refusal distinct from success and never issues reached command, entered frame, inline/compiler admission, runtime effect or Normal completion.

## Scope

Current authored compiler name-effect proof reuse. Three deterministic fixed source controls count parsed regions per immutable lookup point, preserve exact refusals/source/compiler context and reject changed literal or actual lookup world. These counts are implementation assertions, not elapsed-time or native provider observations. All seven providers are not tested; independently executed deep production controls retain separate validation receipts.

## Provider answers

### tcl8.4, tcl8.5, tcl8.6, tcl9.0, tcl9.1, jim, bigip

Status: `not-tested`.

This original-source implementation contract supplies no native process, reached handler, entered frame, contents/value materialisation, completion or edit-authority observation.

## Consumer bindings

- [rust/tcl-binding/src/command_binding/original_compiler_effects.rs](../../../../rust/tcl-binding/src/command_binding/original_compiler_effects.rs), `SourceCompilerNameEffectsCache`: Keep derived completed descendant proofs within one immutable lookup snapshot and reset detached copies.
- [rust/tcl-binding/src/command_binding/original_compiler_effects.rs](../../../../rust/tcl-binding/src/command_binding/original_compiler_effects.rs), `preserves_visits`: Reuse exact original preparation proofs under current state/source/compiler barriers without execution authority.
- [rust/tcl-binding/src/command_binding.rs](../../../../rust/tcl-binding/src/command_binding.rs), `SourceLookupSnapshot`: Retain immutable lookup/baseline ownership independently of nonsemantic derived memo state.
- [rust/tcl-binding/src/command_binding/original_compiler_effects.rs](../../../../rust/tcl-binding/src/command_binding/original_compiler_effects.rs), `command_binding::original_compiler_effects::tests::original_compiler_descendant_proofs_parse_each_region_once_per_lookup_point` (linked): Repeated exact original descendant inquiries share completed proof under one immutable lookup point; deterministic parsed-region counts are not timing/native execution.
- [rust/tcl-binding/src/command_binding/original_compiler_effects.rs](../../../../rust/tcl-binding/src/command_binding/original_compiler_effects.rs), `command_binding::original_compiler_effects::tests::original_compiler_proof_memo_retains_refusals_and_exact_source_context` (linked): Completed refusal and success stay bounded by genuine whole source/channel/configuration/compiler context and detached snapshot identity.
- [rust/tcl-binding/src/command_binding/original_compiler_effects.rs](../../../../rust/tcl-binding/src/command_binding/original_compiler_effects.rs), `command_binding::original_compiler_effects::tests::original_compiler_proof_memo_cannot_cross_a_changed_literal_or_lookup_world` (linked): A cached positive cannot substitute older literal pool or source lookup state for the currently supplied actual world.
