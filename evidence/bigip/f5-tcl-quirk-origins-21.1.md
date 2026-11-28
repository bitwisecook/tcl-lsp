# Why f5-tcl behaves as it does: origins of measured quirks (21.1)

Explanations for behaviour measured on BIG-IP 21.1.0.1 build 0.0.26, gathered on 28 November 2026 for the owner's
request to explain, not only record, what differs from stock Tcl. Each section separates what was observed from what is
inferred. Question file: [f5-tcl-quirk-origins](questions/f5-tcl-quirk-origins.md).

## The Tcl inside each binary

`strings` on the appliance's binaries (patch level strings and characteristic messages):

| Binary | Tcl it carries |
|---|---|
| `/usr/bin/tmm64.pgo_use` | Tcl 8.4.6, statically linked, plus the rule checker's messages (`braces are required around the expression`, `Duplicate event`, `unexpected extra argument`) |
| `/usr/bin/scriptd` (32-bit) | Tcl 8.4.6, statically linked (iApp, iCall; `cli script` shares the build) |
| `/usr/lib64/libtcl8.4.so` | stock Tcl 8.4.13 (`/usr/bin/tclsh8.4`) |
| `/usr/lib/libtcl8.5.so` | stock Tcl 8.5.13 |

The six word operators (`contains`, `equals`, `starts_with`, `ends_with`, `matches_glob`, `matches_regex`) appear as strings
in both `tmm64.pgo_use` and `scriptd` and not in the stock `libtcl8.4.so`: F5's fork adds them in the shared Tcl core,
which is why they work in tmsh, iApp and iCall as well as iRules
([measurement](../tcl/bigip-bq-format-clock-expr-cli.md)).

## `1 << 70` is 64: a stock 8.4.6 bug

Tcl 8.4.20's `ChangeLog` (`~/src/tcl8.4.20/ChangeLog`, the release history since 8.4.0) records, under 2004-09-18,
"generic/tclExecute.c (TEBC-INST_LSHIFT,INST_RSHIFT): Ensure that large shifts end up shifting correctly. [Bug 868467]".
The entry sits after the `8.4.6 TAGGED FOR RELEASE` line and before 8.4.8. Tcl 8.4.6 therefore evaluates `i << i2` with
the C shift, whose count the x86 processor masks to the operand width: 70 mod 64 = 6 in the 64-bit TMM build and 70 mod 32
= 6 in the 32-bit scriptd build, both giving 64. The on-box tclsh 8.4.13 has the fix and prints `0 1 0`
([measurement](../tcl/bigip-bq-format-clock-expr-tmm.md)).

## `format %c` of a negative value gives two characters: a stock 8.4.6 bug

The same `ChangeLog`, 2005-09-07 (between 8.4.11 and 8.4.12): "generic/tclUtf.c (Tcl_UniCharToUtf): Corrected handling of
negative Tcl_UniChar input value. Incorrect handling was producing byte sequences outside of Tcl's legal internal
encoding. [Bug 1283976]". In the unfixed function a negative `int` passes the `ch <= 0x7FF` test and is encoded as the
two bytes `0xC0 | (ch >> 6)` and `0x80 | (ch & 0x3F)`: −1 gives `ff bf`, −127 `fe 81`, −383 `fa 81`, which are exactly the
low bytes measured, read back as two characters because the sequence is not valid UTF-8
([measurement](../tcl/bigip-bq-format-c-negative.md)).

## The rule loader refuses 2- and 3-byte UTF-8

Each sequence below (hexadecimal) was placed between `# x` and `x` on a comment line before `when RULE_INIT { }` and
checked with `tmsh load sys config merge file … verify`; `0` is accepted.

```text
80 0 
81 0 
82 0 
83 0 
84 0 
85 0 
86 0 
87 0 
88 0 
89 0 
8a 0 
8b 0 
8c 0 
8d 0 
8e 0 
8f 0 
90 0 
91 0 
92 0 
93 0 
94 0 
95 0 
96 0 
97 0 
98 0 
99 0 
9a 0 
9b 0 
9c 0 
9d 0 
9e 0 
9f 0 
a0 0 
a1 0 
a2 0 
a3 0 
a4 0 
a5 0 
a6 0 
a7 0 
a8 0 
a9 0 
aa 0 
ab 0 
ac 0 
ad 0 
ae 0 
af 0 
b0 0 
b1 0 
b2 0 
b3 0 
b4 0 
b5 0 
b6 0 
b7 0 
b8 0 
b9 0 
ba 0 
bb 0 
bc 0 
bd 0 
be 0 
bf 0 
c0 0 
c1 0 
c2 0 
c3 0 
c4 0 
c5 0 
c6 0 
c7 0 
c8 0 
c9 0 
ca 0 
cb 0 
cc 0 
cd 0 
ce 0 
cf 0 
d0 0 
d1 0 
d2 0 
d3 0 
d4 0 
d5 0 
d6 0 
d7 0 
d8 0 
d9 0 
da 0 
db 0 
dc 0 
dd 0 
de 0 
df 0 
e0 0 
e1 0 
e2 0 
e3 0 
e4 0 
e5 0 
e6 0 
e7 0 
e8 0 
e9 0 
ea 0 
eb 0 
ec 0 
ed 0 
ee 0 
ef 0 
f0 0 
f1 0 
f2 0 
f3 0 
f4 0 
f5 0 
f6 0 
f7 0 
f8 0 
f9 0 
fa 0 
fb 0 
fc 0 
fd 0 
fe 0 
ff 0 
c280 1 error: [braces are required around the expression
c2bf 1 error: [braces are required around the expression
c3a9 1 error: [braces are required around the expression
dfbf 1 error: [braces are required around the expression
c080 1 error: [braces are required around the expression
c1bf 1 error: [braces are required around the expression
e0a080 1 error: [braces are required around the expression
e4b8ad 1 error: [braces are required around the expression
ed9fbf 1 error: [braces are required around the expression
eda080 1 error: [braces are required around the expression
efbfbf 1 error: [braces are required around the expression
efbbbf 1 error: [braces are required around the expression
f0908080 0 
f09f9880 0 
f48fbfbf 0 
f4908080 0 
f5808080 0 
f0 0 
f09f 0 
f09f98 0 
e4b8 0 
c3 0
```

Observed: every lone byte 0x80–0xFF, every incomplete sequence and every 4-byte sequence (valid or not: `f4 90 80 80`,
`f5 80 80 80`) loads; every complete 2- or 3-byte sequence is refused, including the overlong `c0 80` and `c1 bf` and the
surrogate `ed a0 80`. Those are exactly the sequences Tcl 8.4's decoder (`TCL_UTF_MAX` 3) turns into one character; it
leaves 4-byte leads and stray bytes as one character per byte.

Placement (each rule checked the same way):

```text
char-after-last-command: rc=0 
char-before: rc=1 01070151:3: Rule [/Common/bnc_ro] error: /Common/bnc_ro:2: error: [braces are required around the expression][when RULE_INIT { log local0. x }]
char-in-final-string-no-expr: rc=1 01070151:3: Rule [/Common/bnc_ro] error: /Common/bnc_ro:1: error: [braces are required around the expression][when RULE_INIT { log local0. "é" }]
char-then-braced-if: rc=1 01070151:3: Rule [/Common/bnc_ro] error: /Common/bnc_ro:1: error: [braces are required around the expression][when RULE_INIT { set a "é"; if {1} { log local0. y } }]
char-then-no-expr: rc=1 01070151:3: Rule [/Common/bnc_ro] error: /Common/bnc_ro:1: error: [braces are required around the expression][when RULE_INIT { set a "é"; set b 1 }]
two-chars-then-if: rc=1 01070151:3: Rule [/Common/bnc_ro] error: /Common/bnc_ro:1: error: [braces are required around the expression][when RULE_INIT { set a "éé"; if {1} { log local0. y } }]
char-after-if: rc=1 01070151:3: Rule [/Common/bnc_ro] error: /Common/bnc_ro:1: error: [braces are required around the expression][when RULE_INIT { if {1} { log local0. y }; set a "é" }]
```

A multibyte character after the last `when` block loads; anywhere before or inside one, even with no expression in the
rule, it is refused with `braces are required around the expression`, attached to that `when` block. Inferred, not read
from code: the checker locates each `when` body with offsets that mix character and byte counts, so once a multibyte
character precedes it the body appears not to start with `{`. A character after the last block changes no offset the
checker uses.

## Per-subcommand event checks come from the rule checker's grammar, not from the published schema

`/usr/local/www/docs/irule/irule-schema.json` on the appliance (1,155 entries) carries only `commandName`, `description`,
`examples` and `returnValue`: no event data. The rule checker's grammar (`libtclCheck_tcl`, dumped to
`irule-grammar-21.1.0.1-0.0.26/grammar.json` in the extraction workspace) carries one constraint list per invocation
form, for example `event info` with `BIGIP::jet_checkEvent {{allow LB_FAILED LB_QUEUED PERSIST_DOWN}}` and each
`ACCESS::saml` subcommand with its own `ACCESS_SAML_*` event. Those per-form constraints are the source of the refusals
measured in the [matrix](irule-subcommand-event-matrix-21.1.md). The same grammar also holds per-form profile constraints
(`BIGIP::jet_profile_constraint`, for example `SIP::header names` needs `SIPROUTER` or `SIPSESSION` but `SIP::header value`
also accepts `SIP`), value checks and arities.

## scriptd replaces `proc` with a Tcl wrapper: relative names land in `::`

In `cli script`, iApp and iCall, `::proc` is a Tcl procedure with arguments `name arglist body` and this body
(measured with `info body ::proc`; [cli](../tcl/bigip-bq-scriptd-proc-wrapper-cli.md),
[iApp](../tcl/bigip-bq-scriptd-proc-wrapper-iapp.md), [iCall](../tcl/bigip-bq-scriptd-proc-wrapper-icall.md),
[tclsh 8.4.13 control](../tcl/bigip-bq-scriptd-proc-wrapper-tclsh84.md)):

```text
_OnProcDefine $name
_proc $name $arglist $body
trace add execution $name enter _OnProcExecEnter
trace add execution $name leave _OnProcExecLeave
```

`_proc` is the renamed builtin. Because it runs inside the wrapper's frame, whose namespace is `::`, a relative name
resolves from the global namespace, not from the caller's `namespace eval`:

- `namespace eval ::bnqz { proc p1 {} … }` creates `::p1`, and the proc body runs in `::`. Stock Tcl creates `::bnqz::p1`.
- `proc inner::q` inside `namespace eval ::bnqz` fails with `unknown namespace` because `::inner` does not exist.
- A proc name with a leading `:` inside a namespace is accepted, because it is created in `::` (BIGIP-NAME-007).
- Absolute names (`proc ::bnqz::p4`) and variables (`set v`, `variable w` inside `namespace eval`) behave as in stock Tcl.
- Every proc gets the two execution traces (`trace info execution` lists them).

This explains the scriptd differences in BIGIP-NAME-007, -041 and -043. TMM uses the builtin `proc` and matches stock
Tcl there. Consequence for the LSP: in the tmsh, iApp and iCall dialects, resolve a relative `proc` name against `::`
whatever the enclosing `namespace eval`, and treat the proc body's current namespace as `::`.

## `namespace import` of an already imported command fails: a stock 8.4.6 behaviour

BIGIP-NAME-024 `again` errors with `can't import command "p": already exists` in every F5 context. Tcl 8.4.20's
`ChangeLog`, 2005-07-05 (released in 8.4.11), says: "generic/tclNamesp.c: Allow for [namespace import] of a command over a
previous [namespace import] of itself without throwing an error. [RFE 1230597]". 8.4.6 predates it.

## Variable names after `$` stop at the first non-ASCII byte in TMM only

BIGIP-NAME-039: in TMM, `$SHORTé` substitutes the variable `SHORT` followed by the literal `é`. In scriptd and in
tclsh 8.4.13, the `é` is part of the variable name. Both builds report Tcl 8.4.6, so this is an F5 change confined to the
TMM build, consistent with its treatment of source bytes in rules (see the UTF-8 section above). Inferred, not read from code.
