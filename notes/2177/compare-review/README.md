# C58 / #2177 comparison audit

All commands ran serially with C.UTF-8 locale. C Tcl references were
8.4.20, 8.5.19, 8.6.18, 9.0.4, and 9.1.0. The immutable VM was
/tmp/tcl-since-225/p22/tclvm-after. The .out and .err pairs preserve raw
results. direct.tcl invokes the computed subcommand with direct
arguments, so it avoids serialising values in an eval string.
cold.tcl also invokes simple literal subcommands and checks cold
inputs before any count or range is taken. compare.tcl is an extra
eval control and agrees on the common rows.

## What C Tcl does

| Comparison | 8.4 and 8.5 | 8.6 | 9.0 and 9.1 |
| --- | --- | --- | --- |
| U+1D11E compared with whole range or forced materialised slice | equal | equal | equal |
| Either representation compared with U+00F0 U+009D U+0084 U+009E | equal | greater | greater |
| U+1D11E vs U+1D122, largest positive bound still equal | 3 | 1 | none |
| U+1D11E vs U+E000 | less | less | greater |
| Deseret capital vs lowercase, unbounded nocase | unequal | unequal | equal |

The same representation rules hold with É before and z after the
supplementary character. A late mismatch after É plus three legacy
units remains equal at bound 4 only in 8.4/8.5. An omitted or negative
bound compares all units. Bound zero always compares equal.
Nocase compares one converted unit to one unit. İ/i, Ⱥ/ⱥ and Ⱦ/ⱦ
compare equal on all five releases. The latter pairs expand encoded
UTF-8 byte width, so the existing case conversion helper's width
guard cannot be reused as-is. The ASCII, BMP ordering, embedded NUL
and tested binary comparisons agree on the frozen VM.

Frozen VM gives 0/1 for equal/compare on the 8.4/8.5 literal and
materialised slice, while it gives 1/0 for slice versus glyphs.
It lacks the 8.6 half-pair prefix and ordering behavior. Full lowercase
also miscompares İ/i in all profiles. The same 8.x representation
difference affects expr eq, fallback == and <, independently of
string command dispatch.

## Small shared seam

Place ordered text comparison next to compare in tcl-cmd-core::string.
Use the TclText owner's indexed_units, apply unrestricted simple
lowercase per addressed unit where requested, and compare the bounded
iterators lexicographically. An unbounded scalar canonical path can
keep byte order only where it is equivalent and Tcl's object/byte
semantics are already represented. Use the same command comparator
for VM STR_CMP and STR_EQ used by compiled string forms. If expression
parity is in scope, use it for the string branch of native bytecode,
native ExprOps and WASM ExprOps, retaining numeric comparison precedence
and the existing NaN behavior. Any compiler folding consumer must
carry the relevant release axis.

Do not change structural equality/hashing on TclText. It serves
interning, caches, dictionaries, and object identities whose contracts
are not established by this command oracle. Also preserve ordered
bytearrays, malformed external bytes, and type effects. The normal
character text seam does not yet expose all of C's pure-bytearray
distinctions. Verify exact string match and switch separately before
changing shared STR_EQ, since codegen uses it outside string equal.
Avoid changing list membership or regexp equality as a side effect.

No Cargo command ran and no checkout was edited.

## Draft patches

test-first.patch adds a cross-release product test and an explicit
STR_CMP assembly test. regression.tcl is the product fixture saved in
standalone form. It covers plain computed equal/compare; bare literal
equal/compare; computed equal -length; static compare -length and equal
-nocase; computed combined -nocase/-length and length zero; and
case-sensitive pure-binary order, equality and bounds. It uses both the
materialised mixed string and its Latin-1 counterpart. The C Tcl
expectations are pinned in the test. The immutable VM is red across all
five releases (Tcl 9 differences are the pre-existing İ/i no-case gap).

fix.patch shares the comparator between the native and WASM string
command adapters and VM STR_CMP. Tcl 8 bare string equal compiles to
ordinary command dispatch so it reaches the same comparator. Tcl 9 bare
string equal can still emit STR_EQ. STR_EQ, expr, string match and
regular expression dispatch changes remain outside the patch. The
existing TclText adapter calls still decide string and byte-array
materialisation. The Tcl 9 unbounded case-sensitive path still uses byte
order, and pure-binary result controls are in the test. Lowercase
conversion retains its existing width guard; comparison uses the same
simple mapping without that guard.

No active equal/compare direct value transfer or constant fold was
found. Both names have a runtime-invariant intrinsic key in
tcl-registry/src/intrinsic.rs, but mixed_region_plan.rs currently rejects
both for boxed intrinsic execution and only admits StringLength. Any
future release-crossing comparison fold or boxed intrinsic path needs
character-model guards before enabling it. This draft does not change
the unused invariant-key metadata.

Patches were generated from base 4df95ee01 by editing temporary text
copies in this directory. Rustfmt and git apply --check
--whitespace=error-all passed. No Cargo commands ran, neither patch was
applied, and candidate green remains pending.
