# tcl-lsp — a language server and toolchain for Tcl
# Copyright (C) 2026 James Deucker (bitwisecook) <https://github.com/bitwisecook>
# SPDX-License-Identifier: AGPL-3.0-or-later
"""RULE_INIT value probes and rule-loader acceptance probes (plan Q27-Q30; bigip-name-checks section 6)."""

from __future__ import annotations

RA = "/Common/bnc_ra"
CASES: list[dict] = []


def ri(slug, title, question, body, tag, assumptions="", **kw):
    """A rule that only runs in RULE_INIT; not attached to a virtual server."""
    CASES.append(
        dict(
            slug=slug,
            title=title,
            question=question,
            rules={RA: body},
            traffic=[],
            tag=tag,
            assumptions=assumptions
            or "The rule is not attached to a virtual server; `RULE_INIT` runs on every TMM when it loads.",
            attach=False,
            pool=False,
            profiles=None,
            **kw,
        )
    )


def logs(tag, exprs):
    """One log line per labelled script, each evaluated under catch from a variable (no load-time folding)."""
    lines = []
    for label, script in exprs:
        lines.append(
            f'set s {{{script}}}\nset c [catch {{eval $s}} r]\nlog local0. "{tag}|{label}|$c|$r"'
        )
    return "when RULE_INIT {\n" + "\n".join(lines) + "\n}"


def logs_literal(tag, exprs):
    """One log line per labelled script, written literally in the handler under catch."""
    lines = []
    for label, script in exprs:
        lines.append(f'set c [catch {{{script}}} r]\nlog local0. "{tag}|{label}|$c|$r"')
    return "when RULE_INIT {\n" + "\n".join(lines) + "\n}"


ri(
    "format-c-negative",
    "`format %c` of a negative value in TMM",
    "plan Q27: `format %c -383` gives two characters under `tmm` (hex `fe81` was reported) where tclsh 8.4.20 gives "
    "one. What exactly does TMM 21.1 produce for negative and large `%c` operands? The answer decides the "
    "constant folder's `format` model for `f5-irules`.",
    "when RULE_INIT {\nforeach v {65 -1 -383 -127 255 256 65535 65536 -65536} {\n"
    'set c [catch {format %c $v} r]\nbinary scan $r H* h\nlog local0. "BNC27|$v|$c|[string length $r]|$h"\n}\n}',
    "BNC27",
)

ri(
    "string-length-bmp-and-astral",
    "Character counts of BMP and astral literals in TMM",
    "plan Q28 (TMM half) and bigip-name-checks section 6 item 11 (issue #2151): what does `string length` count "
    "for a BMP literal and for a 4-byte UTF-8 character, and what does `scan %c` return for the first "
    "character? `4 240` means bytes beyond the BMP, `2 55357` UTF-16 code units, `1 128512` code points. "
    "`Family::F5Irules` currently answers `Utf16CodeUnits` with no measurement.",
    "when RULE_INIT {\n"
    'set s [encoding convertfrom utf-8 "\\xF0\\x9F\\x98\\x80"]\nscan [string index $s 0] %c f\nlog local0. "BNC28|astral-convertfrom|[string length $s]|$f"\n'
    'set s "\\u00e9\\u4e2d"\nscan [string index $s 1] %c f\nlog local0. "BNC28|bmp-escape|[string length $s]|$f|[string bytelength $s]"\n'
    'set s "é中😀"\nlog local0. "BNC28|literal-utf8|[string length $s]|[string bytelength $s]"\n'
    "}",
    "BNC28",
)

ri(
    "format-alternate-forms",
    "`format %#x 0` and `format %#o 8` in TMM",
    "plan Q29: what do the alternate forms print in TMM? C99 and Tcl 8.4 differ from later Tcl for zero "
    "with `%#x` and for `%#o`.",
    logs(
        "BNC29",
        [
            ("x0", "format %#x 0"),
            ("o8", "format %#o 8"),
            ("x255", "format %#x 255"),
            ("o0", "format %#o 0"),
            ("X255", "format %#X 255"),
        ],
    ),
    "BNC29",
)

ri(
    "clock-forms",
    "`clock add`, `clock format %Ez` and `clock scan -format` in TMM",
    "plan Q30: which `clock` subcommands and options exist in TMM? `clock add` and `clock scan -format` are "
    "Tcl 8.5; `%Ez` is a Tcl 8.5 format group.",
    logs(
        "BNC30",
        [
            ("add", "clock add 0 1 day"),
            ("format-Ez", "clock format 0 -format %Ez -gmt 1"),
            ("format-basic", "clock format 86400 -format {%Y-%m-%d %H:%M:%S} -gmt 1"),
            ("scan-format", "clock scan {2026-01-02} -format {%Y-%m-%d} -gmt 1"),
            ("scan-free", "clock scan {2026-01-02 00:00:00} -gmt 1"),
            ("milliseconds", "string is integer [clock milliseconds]"),
            ("microseconds", "string is integer [clock microseconds]"),
        ],
    ),
    "BNC30",
)

ri(
    "expr-wide-shift",
    "`expr {1 << 70}` in TMM",
    "bigip-name-checks section 6 item 10: the constant folder folds `1 << 70` to 0 under `f5-irules`, as "
    "tclsh 8.4.20 does. Anything other than `0 1 0` means the F5 profile needs its own arithmetic model "
    "(`tcl_expr_eval::tests::the_old_folder_stays_within_the_targets_tower`).",
    'when RULE_INIT { log local0. "BNC10|[expr {1 << 70}] [expr {(1 << 70) == 0}] [expr {-(1 << 70)}]" }',
    "BNC10",
)

ri(
    "expr-prefix-before-word-comparison",
    "A prefix operator before an iRules word comparison",
    "bigip-name-checks section 6 item 12 (issue #2165): does TMM group `! A contains B` as `(! A) contains B` "
    "(the compiler's `UNARY_BP`) or as `! (A contains B)` (`tcl-irule-test`'s `expr_ops.tcl`)?",
    'when RULE_INIT {\nlog local0. "BNC12|[catch {expr {! "abc" contains "z"}} r1] $r1 | [catch {expr {not 1 starts_with ""}} r2] $r2"\n'
    'log local0. "BNC12b|[catch {expr {! ("abc" contains "z")}} r3] $r3 | [catch {expr {(! "abc") contains "z"}} r4] $r4"\n}',
    "BNC12",
)

ri(
    "expr-constant-integers",
    "Constant integer expressions with a leading zero in TMM",
    "bigip-name-checks section 6 item 13: the optimiser folds constant F5 expressions by the 8.4 rule "
    "(`expr {010 + 1}` is 9). Anything other than `3 9 -8` means the fold must stop for TMM.",
    'when RULE_INIT { log local0. "BNC13|[expr {1 + 2}] [expr {010 + 1}] [expr {-010}]" }',
    "BNC13",
)

ri(
    "expr-double-overflow",
    "Double overflow in TMM `expr`",
    "bigip-name-checks section 6 item 14: tclsh 8.4.20 raises `floating-point value too large to represent` "
    "for `expr {1e308 * 10}`; if TMM prints `Inf`, the F5 profile widens like Tcl 8.5.",
    'when RULE_INIT { set c [catch {expr {1e308 * 10}} r]; log local0. "BNC14|$c|$r" }',
    "BNC14",
)

ri(
    "expr-word-operators-literals",
    "Word comparison operators on literals in TMM",
    'bigip-name-checks section 6 item 15: the optimiser folds `if {"abcde" contains "cd"}` to its body. '
    "Expected `1 1 1 1`.",
    'when RULE_INIT { log local0. "BNC15|[expr {"abcde" contains "cd"}] [expr {"abcde" starts_with "ab"}] [expr {"abcde" ends_with "de"}] [expr {"abc" equals "abc"}]" }',
    "BNC15",
)

ri(
    "expr-word-booleans",
    "Word boolean operators in TMM `expr`",
    "bigip-name-checks section 6 item 22 (TS-04): do `and`, `or` and `not` work in TMM `expr` "
    "(stock tclsh rejects them)? Expected `1 0 1 1 1`.",
    'when RULE_INIT { log local0. "BNC22|[expr {1 and 1}] [expr {1 and 0}] [expr {not 0}] [expr {1 or 0}] [expr {"a" eq "a"}]" }',
    "BNC22",
)

ri(
    "lassign-availability",
    "`lassign` in TMM",
    "bigip-name-checks section 6 item 32: does TMM have `lassign`, with the Tcl 8.5 grammar? "
    "`tcl-irule-test`'s `harness_runs_the_tmm_84_surface` uses it and the Rust VM refuses it under `f5-irules`.",
    logs(
        "BNC32",
        [
            ("assign", "list [lassign {a b c} x y] $x $y"),
            ("no-vars", "lassign {a b}"),
            ("extra-vars", "list [lassign {a b c} x y z w] $w"),
            ("info", "info commands lassign"),
        ],
    ),
    "BNC32",
    assumptions="The rule is not attached; each script is held in a variable and run with `eval` under "
    "`catch`, so the rule loader does not see a literal `lassign`. A separate literal case records load acceptance.",
)
ri(
    "lassign-literal-load",
    "A literal `lassign` in a `RULE_INIT` body",
    "bigip-name-checks section 6 item 32, load half: does the rule loader accept a literal `lassign` call?",
    'when RULE_INIT { set c [catch {lassign {a b c} x y} r]; log local0. "BNC32L|$c|$r|$x|$y" }',
    "BNC32L",
)

ri(
    "numeric-reading-after-other-command",
    "A source literal read numerically after another command read it",
    "bigip-name-checks section 6 item 17: on tclsh 8.4.20 to 9.1.0 the numeric reading of a variable holding "
    "a source literal follows its string whatever read it first. tclsh 8.4.20 prints `2` for the first five and `9` "
    "for the sixth. If TMM prints `2.0` for any, F5 must keep declining the fold.",
    "proc g {} {format %f 1}\nwhen RULE_INIT {\n"
    'set a 1; format %f $a; log local0. "BNC17n|f|[expr {$a + 1}]"\n'
    'set a 1; format %e $a; log local0. "BNC17n|e|[expr {$a + 1}]"\n'
    'set a 1; lsort -real [list $a 0]; log local0. "BNC17n|lsort|[expr {$a + 1}]"\n'
    'set a 1; binary format d $a; log local0. "BNC17n|binary|[expr {$a + 1}]"\n'
    'set a 1; expr {double($a)}; log local0. "BNC17n|double|[expr {$a + 1}]"\n'
    'set a 010; format %f $a; log local0. "BNC17n|octal|[expr {$a + 1}]"\n'
    'call g; set a 1; format %f $a; log local0. "BNC17n|after-call|[expr {$a + 1}]"\n}',
    "BNC17n",
    assumptions="Run in `RULE_INIT` rather than the `HTTP_REQUEST` the check names; the rule is not attached.",
)

# bigip-name-checks section 6 item 18: rule-loader acceptance of top-level statements
L18 = (
    "bigip-name-checks section 6 item 18: the rule loader's treatment of top-level statements, "
    "procs named like keywords and file-level `priority`. `rule_loader_rejection` in "
    "`rust/tcl-compiler/src/command_binding/rule_declaration.rs` and its tests wait on these answers. Case: {c}"
)
for key, body in (
    (
        "a-top-level-proc-call",
        "proc bnq18p {} { return 1 }\nbnq18p\nwhen RULE_INIT { log local0. BNC18|a }",
    ),
    (
        "b-call-control",
        'proc bnq18p {} { return 1 }\nwhen RULE_INIT { log local0. "BNC18|b|[call bnq18p]" }',
    ),
    ("c0-unknown-top-level", "bnq18nosuch\nwhen RULE_INIT { log local0. BNC18|c0 }"),
    (
        "c-unknown-then-proc",
        'bnq18nosuch\nproc bnq18q {} { return 1 }\nwhen RULE_INIT { log local0. "BNC18|c|[call bnq18q]" }',
    ),
    (
        "d-proc-named-when",
        "proc when {args} { log local0. BNC18|d|CUSTOM }\nwhen RULE_INIT { log local0. BNC18|d|handler }",
    ),
    (
        "e-priority-variable",
        "set bnq18p 700\npriority $bnq18p\nwhen RULE_INIT { log local0. BNC18|e }",
    ),
    (
        "cf01-valid-proc-after-malformed",
        'when HTTP_REQUEST\nproc bad_proc\nproc valid_proc {} { return ok }\nwhen RULE_INIT { log local0. "BNC18|cf01|[call valid_proc]" }',
    ),
    (
        "cf02-when-nested-in-proc",
        'proc helper {} { when HTTP_REQUEST { log local0. nested } ; return ok }\nwhen RULE_INIT { log local0. "BNC18|cf02|[call helper]" }',
    ),
    (
        "ts07-proc-named-like-event",
        'proc HTTP_RESPONSE {} { return proc-ran }\nwhen RULE_INIT { log local0. "BNC18|ts07|[call HTTP_RESPONSE]" }',
    ),
):
    ri(
        f"loader-{key}",
        f"Rule loader: {key.split('-', 1)[1].replace('-', ' ')}",
        L18.format(c=key),
        body,
        "BNC18",
    )

# bigip-name-checks section 6 item 18 (f): literal priority spellings
for spelling in (
    "10",
    "010",
    "+10",
    "0xA",
    "1_0",
    "9223372036854775808",
    "1001",
    "-1",
    "0",
):
    safe = spelling.replace("+", "plus").replace("_", "u").replace("-", "minus")
    ri(
        f"loader-priority-event-{safe}",
        f"Event priority spelling `{spelling}`",
        "bigip-name-checks section 6 item 18 (f): which literal spellings does `when EVENT priority TOKEN` accept, "
        "and what effective priority results? Consumers: `tcl_syntax::event_handler` and the rule-loader "
        "file-priority proof. Acceptance only; ordering is measured separately on accepted spellings.",
        f'when RULE_INIT priority {spelling} {{ log local0. "BNC18f|event|{spelling}" }}',
        "BNC18f",
    )
    ri(
        f"loader-priority-file-{safe}",
        f"File priority spelling `{spelling}`",
        "bigip-name-checks section 6 item 18 (f): which literal spellings does a file-level `priority TOKEN` accept?",
        f'priority {spelling}\nwhen RULE_INIT {{ log local0. "BNC18f|file|{spelling}" }}',
        "BNC18f",
    )

# The tmsh config parser refused the bare top-level statements of item 18 before the rule loader saw them
# ("unknown property"); the same texts sent through iControl REST reach mcpd's rule loader directly.
for key, body in (
    (
        "a-top-level-proc-call",
        "proc bnq18p {} { return 1 }\nbnq18p\nwhen RULE_INIT { log local0. BNC18|a }",
    ),
    ("c0-unknown-top-level", "bnq18nosuch\nwhen RULE_INIT { log local0. BNC18|c0 }"),
    (
        "c-unknown-then-proc",
        'bnq18nosuch\nproc bnq18q {} { return 1 }\nwhen RULE_INIT { log local0. "BNC18|c|[call bnq18q]" }',
    ),
    (
        "e-priority-variable",
        "set bnq18p 700\npriority $bnq18p\nwhen RULE_INIT { log local0. BNC18|e }",
    ),
    (
        "e2-priority-literal-control",
        "priority 700\nwhen RULE_INIT { log local0. BNC18|e2 }",
    ),
):
    ri(
        f"loader-rest-{key}",
        f"Rule loader through REST: {key.split('-', 1)[1].replace('-', ' ')}",
        L18.format(c=key)
        + " This copy was submitted as the `apiAnonymous` definition of an iControl REST "
        "`POST /mgmt/tm/ltm/rule`, so the text reaches mcpd's rule loader without the tmsh configuration parser.",
        body,
        "BNC18",
        via="rest",
        assumptions="The definition was created with `curl -u admin: -X POST http://localhost:8100/mgmt/tm/ltm/rule` "
        "on the appliance (local trust); `REST <status>` is the HTTP status, followed by the error message when not 200. "
        "The rule is not attached to a virtual server.",
    )

ri(
    "string-length-astral-eval",
    "Character counts of BMP and astral strings in TMM, script held in a variable",
    "plan Q28 (TMM half) and bigip-name-checks section 6 item 11 (issue #2151): what does `string length` count "
    "for a 4-byte UTF-8 character and for BMP characters, and what does `scan %c` return for the first character? "
    "`4 240` means `BmpCharsElseUtf8Bytes` (stock 8.4.20), `2 55357` `Utf16CodeUnits` (the current "
    "`Family::F5Irules` value, unmeasured), `1 128512` neither. A literal version of this rule was refused at load "
    "with `braces are required around the expression`, so the scripts are held in variables.",
    logs(
        "BNC28",
        [
            (
                "astral",
                'set s [encoding convertfrom utf-8 "\\xF0\\x9F\\x98\\x80"]; scan [string index $s 0] %c f; list [string length $s] $f',
            ),
            (
                "bmp-escape",
                'set s "\\u00e9\\u4e2d"; scan [string index $s 1] %c f; list [string length $s] $f [string bytelength $s]',
            ),
            (
                "literal-utf8",
                'set s "é中😀"; list [string length $s] [string bytelength $s]',
            ),
            (
                "emoji-literal-index",
                'set s "😀"; scan [string index $s 0] %c f; list [string length $s] $f',
            ),
        ],
    ),
    "BNC28",
)
ri(
    "string-length-literal-refused",
    "The literal character-count rule that the loader refused",
    "plan Q28: the literal form of the character-count probe; recorded because the loader refused it.",
    'when RULE_INIT {\nset s [encoding convertfrom utf-8 "\\xF0\\x9F\\x98\\x80"]\nscan [string index $s 0] %c f\n'
    'log local0. "BNC28L|[string length $s]|$f"\n}',
    "BNC28L",
)

ri(
    "name-055-rename-builtin",
    "BIGIP-NAME-055: renaming `IP::tos` and back on every TMM",
    "bigip-name-checks BIGIP-NAME-055: can a built-in iRules command be renamed at run time, and does the old name stop "
    "resolving? If so, a run-time `rename` invalidates the registry's static binding for that name on that TMM. The owner "
    "permitted destructive checks on the lab unit on 2026-11-28.",
    """when RULE_INIT {
    set bnc_id BIGIP-NAME-055
    set bnc_obs {
        ren {set c [catch {rename ::IP::tos ::bnc_keep55} m]; set w [list [namespace which -command ::IP::tos] [namespace which -command ::bnc_keep55]]; set b [catch {rename ::bnc_keep55 ::IP::tos} m2]; list $c $m $w $b $m2 [namespace which -command ::IP::tos]}
    }
    set bnc_w {foreach n [namespace children :: ::bnq*] {namespace delete $n}; foreach c [info commands ::bnq*] {rename $c {}}; foreach v [info vars ::bnq*] {catch {unset $v}}}
    catch {uplevel #0 $bnc_w}
    foreach {bnc_l bnc_s} $bnc_obs {
        set bnc_rc [catch {uplevel #0 $bnc_s} bnc_r]; regsub -all {[\\r\\n]+} $bnc_r { / } bnc_r
        log local0. "BNC|$bnc_id|tmm[TMM::cmp_unit]|$bnc_l|$bnc_rc|$bnc_r"
    }
    catch {uplevel #0 $bnc_w}
}""",
    "BNC|BIGIP-NAME-055",
    assumptions="The check's text exactly, in an unattached rule. TMM was restarted afterwards as a precaution.",
)
