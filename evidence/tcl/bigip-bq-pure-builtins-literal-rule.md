# Item 33: the pure-builtins rule as generated

## Question

bigip-name-checks section 6 item 33 (issue #1712): are the 36 core builtins TMM shares with Tcl 8.4 pure under `f5-irules`? `scripts/dev/bigip-probes/suites/12-pure-builtins.tcl` run through the appliance's `tclsh8.4` prints the reference lines and the rule; a builtin is evidenced pure when each of its `got` lines matches its `ref` line.

Filed under [pure-builtins](../bigip/questions/pure-builtins.md).

## Assumptions

Run on 2026-11-28 UTC against BIG-IP 21.1.0.1 build 0.0.26, VE on `tank`, single NIC, 4 TMMs, LTM/APM/ASM provisioned. The fragment below was merged with `tmsh load sys config merge file` after every object name it uses was proved absent. A virtual server `/Common/bnc_vs` on 192.168.9.24:19912 with profiles `{ tcp {} http {} }`, SNAT automap and pool `/Common/bnc_pool` (one member, a plain HTTP/1.1 server on the traffic host that answers `backend <path> <request headers>`) then attached the rules in the order shown. Everything was deleted afterwards and proved absent; the configuration was never saved.

The rule is exactly what `tclsh8.4 suites/12-pure-builtins.tcl` printed after `---` on the appliance. It was refused at load, so no `got` line exists for it.

## Script

```tcl-visible
ltm rule /Common/bnc_ra {
when HTTP_REQUEST {
    set before {}; set after {}; set result {}
    set before [list [lsort [info vars]] [lsort [info procs]]]
    if {[catch {concat a {b c} {}} result]} {set result "error: $result"}
    set after [list [lsort [info vars]] [lsort [info procs]]]
    if {$before ne $after} {append result " CHANGED"}
    log local0. "got concat-1 $result"
    set before [list [lsort [info vars]] [lsort [info procs]]]
    if {[catch {concat " a " "\{b\}"} result]} {set result "error: $result"}
    set after [list [lsort [info vars]] [lsort [info procs]]]
    if {$before ne $after} {append result " CHANGED"}
    log local0. "got concat-2 $result"
    set before [list [lsort [info vars]] [lsort [info procs]]]
    if {[catch {format %s-%d-%05.2f x 7 3.14159} result]} {set result "error: $result"}
    set after [list [lsort [info vars]] [lsort [info procs]]]
    if {$before ne $after} {append result " CHANGED"}
    log local0. "got format-1 $result"
    set before [list [lsort [info vars]] [lsort [info procs]]]
    if {[catch {format %c 233} result]} {set result "error: $result"}
    set after [list [lsort [info vars]] [lsort [info procs]]]
    if {$before ne $after} {append result " CHANGED"}
    log local0. "got format-2 $result"
    set before [list [lsort [info vars]] [lsort [info procs]]]
    if {[catch {format %q 1} result]} {set result "error: $result"}
    set after [list [lsort [info vars]] [lsort [info procs]]]
    if {$before ne $after} {append result " CHANGED"}
    log local0. "got format-3 $result"
    set before [list [lsort [info vars]] [lsort [info procs]]]
    if {[catch {join {a b {c d}} -} result]} {set result "error: $result"}
    set after [list [lsort [info vars]] [lsort [info procs]]]
    if {$before ne $after} {append result " CHANGED"}
    log local0. "got join-1 $result"
    set before [list [lsort [info vars]] [lsort [info procs]]]
    if {[catch {join {}} result]} {set result "error: $result"}
    set after [list [lsort [info vars]] [lsort [info procs]]]
    if {$before ne $after} {append result " CHANGED"}
    log local0. "got join-2 $result"
    set before [list [lsort [info vars]] [lsort [info procs]]]
    if {[catch {list a {b c} "d e" \{} result]} {set result "error: $result"}
    set after [list [lsort [info vars]] [lsort [info procs]]]
    if {$before ne $after} {append result " CHANGED"}
    log local0. "got list-1 $result"
    set before [list [lsort [info vars]] [lsort [info procs]]]
    if {[catch {llength {a {b c} d}} result]} {set result "error: $result"}
    set after [list [lsort [info vars]] [lsort [info procs]]]
    if {$before ne $after} {append result " CHANGED"}
    log local0. "got llength-1 $result"
    set before [list [lsort [info vars]] [lsort [info procs]]]
    if {[catch {llength "a \{"} result]} {set result "error: $result"}
    set after [list [lsort [info vars]] [lsort [info procs]]]
    if {$before ne $after} {append result " CHANGED"}
    log local0. "got llength-2 $result"
    set before [list [lsort [info vars]] [lsort [info procs]]]
    if {[catch {lindex {a b c} end-1} result]} {set result "error: $result"}
    set after [list [lsort [info vars]] [lsort [info procs]]]
    if {$before ne $after} {append result " CHANGED"}
    log local0. "got lindex-1 $result"
    set before [list [lsort [info vars]] [lsort [info procs]]]
    if {[catch {lindex {a b c} 5} result]} {set result "error: $result"}
    set after [list [lsort [info vars]] [lsort [info procs]]]
    if {$before ne $after} {append result " CHANGED"}
    log local0. "got lindex-2 $result"
    set before [list [lsort [info vars]] [lsort [info procs]]]
    if {[catch {lindex {a {b c}} 1 0} result]} {set result "error: $result"}
    set after [list [lsort [info vars]] [lsort [info procs]]]
    if {$before ne $after} {append result " CHANGED"}
    log local0. "got lindex-3 $result"
    set before [list [lsort [info vars]] [lsort [info procs]]]
    if {[catch {linsert {a b} 1 x y} result]} {set result "error: $result"}
    set after [list [lsort [info vars]] [lsort [info procs]]]
    if {$before ne $after} {append result " CHANGED"}
    log local0. "got linsert-1 $result"
    set before [list [lsort [info vars]] [lsort [info procs]]]
    if {[catch {linsert {a b} end+1 x} result]} {set result "error: $result"}
    set after [list [lsort [info vars]] [lsort [info procs]]]
    if {$before ne $after} {append result " CHANGED"}
    log local0. "got linsert-2 $result"
    set before [list [lsort [info vars]] [lsort [info procs]]]
    if {[catch {lrange {a b c d} 1 end} result]} {set result "error: $result"}
    set after [list [lsort [info vars]] [lsort [info procs]]]
    if {$before ne $after} {append result " CHANGED"}
    log local0. "got lrange-1 $result"
    set before [list [lsort [info vars]] [lsort [info procs]]]
    if {[catch {lrange {a b} 3 1} result]} {set result "error: $result"}
    set after [list [lsort [info vars]] [lsort [info procs]]]
    if {$before ne $after} {append result " CHANGED"}
    log local0. "got lrange-2 $result"
    set before [list [lsort [info vars]] [lsort [info procs]]]
    if {[catch {lreplace {a b c} 1 1 x y} result]} {set result "error: $result"}
    set after [list [lsort [info vars]] [lsort [info procs]]]
    if {$before ne $after} {append result " CHANGED"}
    log local0. "got lreplace-1 $result"
    set before [list [lsort [info vars]] [lsort [info procs]]]
    if {[catch {lreplace {a b c} 5 6} result]} {set result "error: $result"}
    set after [list [lsort [info vars]] [lsort [info procs]]]
    if {$before ne $after} {append result " CHANGED"}
    log local0. "got lreplace-2 $result"
    set before [list [lsort [info vars]] [lsort [info procs]]]
    if {[catch {split a.b..c .} result]} {set result "error: $result"}
    set after [list [lsort [info vars]] [lsort [info procs]]]
    if {$before ne $after} {append result " CHANGED"}
    log local0. "got split-1 $result"
    set before [list [lsort [info vars]] [lsort [info procs]]]
    if {[catch {split "\xe9x" {}} result]} {set result "error: $result"}
    set after [list [lsort [info vars]] [lsort [info procs]]]
    if {$before ne $after} {append result " CHANGED"}
    log local0. "got split-2 $result"
    set before [list [lsort [info vars]] [lsort [info procs]]]
    if {[catch {info complete "set x \{"} result]} {set result "error: $result"}
    set after [list [lsort [info vars]] [lsort [info procs]]]
    if {$before ne $after} {append result " CHANGED"}
    log local0. "got info-complete-1 $result"
    set before [list [lsort [info vars]] [lsort [info procs]]]
    if {[catch {info sharedlibextension} result]} {set result "error: $result"}
    set after [list [lsort [info vars]] [lsort [info procs]]]
    if {$before ne $after} {append result " CHANGED"}
    log local0. "got info-sharedlibextension-1 $result"
    set before [list [lsort [info vars]] [lsort [info procs]]]
    if {[catch {namespace qualifiers ::a::b::c} result]} {set result "error: $result"}
    set after [list [lsort [info vars]] [lsort [info procs]]]
    if {$before ne $after} {append result " CHANGED"}
    log local0. "got namespace-qualifiers-1 $result"
    set before [list [lsort [info vars]] [lsort [info procs]]]
    if {[catch {namespace tail ::a::b::c} result]} {set result "error: $result"}
    set after [list [lsort [info vars]] [lsort [info procs]]]
    if {$before ne $after} {append result " CHANGED"}
    log local0. "got namespace-tail-1 $result"
    set before [list [lsort [info vars]] [lsort [info procs]]]
    if {[catch {file extension /a/b.c.d} result]} {set result "error: $result"}
    set after [list [lsort [info vars]] [lsort [info procs]]]
    if {$before ne $after} {append result " CHANGED"}
    log local0. "got file-extension-1 $result"
    set before [list [lsort [info vars]] [lsort [info procs]]]
    if {[catch {file rootname /a/b.c.d} result]} {set result "error: $result"}
    set after [list [lsort [info vars]] [lsort [info procs]]]
    if {$before ne $after} {append result " CHANGED"}
    log local0. "got file-rootname-1 $result"
    set before [list [lsort [info vars]] [lsort [info procs]]]
    if {[catch {string bytelength "\xe9"} result]} {set result "error: $result"}
    set after [list [lsort [info vars]] [lsort [info procs]]]
    if {$before ne $after} {append result " CHANGED"}
    log local0. "got string-bytelength-1 $result"
    set before [list [lsort [info vars]] [lsort [info procs]]]
    if {[catch {string compare -nocase -length 2 ABc abd} result]} {set result "error: $result"}
    set after [list [lsort [info vars]] [lsort [info procs]]]
    if {$before ne $after} {append result " CHANGED"}
    log local0. "got string-compare-1 $result"
    set before [list [lsort [info vars]] [lsort [info procs]]]
    if {[catch {string equal -nocase A a} result]} {set result "error: $result"}
    set after [list [lsort [info vars]] [lsort [info procs]]]
    if {$before ne $after} {append result " CHANGED"}
    log local0. "got string-equal-1 $result"
    set before [list [lsort [info vars]] [lsort [info procs]]]
    if {[catch {string first b abcb 2} result]} {set result "error: $result"}
    set after [list [lsort [info vars]] [lsort [info procs]]]
    if {$before ne $after} {append result " CHANGED"}
    log local0. "got string-first-1 $result"
    set before [list [lsort [info vars]] [lsort [info procs]]]
    if {[catch {string index abc end-1} result]} {set result "error: $result"}
    set after [list [lsort [info vars]] [lsort [info procs]]]
    if {$before ne $after} {append result " CHANGED"}
    log local0. "got string-index-1 $result"
    set before [list [lsort [info vars]] [lsort [info procs]]]
    if {[catch {string last b abcb 2} result]} {set result "error: $result"}
    set after [list [lsort [info vars]] [lsort [info procs]]]
    if {$before ne $after} {append result " CHANGED"}
    log local0. "got string-last-1 $result"
    set before [list [lsort [info vars]] [lsort [info procs]]]
    if {[catch {string length "\xe9x"} result]} {set result "error: $result"}
    set after [list [lsort [info vars]] [lsort [info procs]]]
    if {$before ne $after} {append result " CHANGED"}
    log local0. "got string-length-1 $result"
    set before [list [lsort [info vars]] [lsort [info procs]]]
    if {[catch {string map -nocase {A 1 b 2} aAbB} result]} {set result "error: $result"}
    set after [list [lsort [info vars]] [lsort [info procs]]]
    if {$before ne $after} {append result " CHANGED"}
    log local0. "got string-map-1 $result"
    set before [list [lsort [info vars]] [lsort [info procs]]]
    if {[catch {string match -nocase {[a-c]*} Bx} result]} {set result "error: $result"}
    set after [list [lsort [info vars]] [lsort [info procs]]]
    if {$before ne $after} {append result " CHANGED"}
    log local0. "got string-match-1 $result"
    set before [list [lsort [info vars]] [lsort [info procs]]]
    if {[catch {string range abcdef 2 end-1} result]} {set result "error: $result"}
    set after [list [lsort [info vars]] [lsort [info procs]]]
    if {$before ne $after} {append result " CHANGED"}
    log local0. "got string-range-1 $result"
    set before [list [lsort [info vars]] [lsort [info procs]]]
    if {[catch {string repeat ab 3} result]} {set result "error: $result"}
    set after [list [lsort [info vars]] [lsort [info procs]]]
    if {$before ne $after} {append result " CHANGED"}
    log local0. "got string-repeat-1 $result"
    set before [list [lsort [info vars]] [lsort [info procs]]]
    if {[catch {string replace abcdef 1 2 XY} result]} {set result "error: $result"}
    set after [list [lsort [info vars]] [lsort [info procs]]]
    if {$before ne $after} {append result " CHANGED"}
    log local0. "got string-replace-1 $result"
    set before [list [lsort [info vars]] [lsort [info procs]]]
    if {[catch {string tolower "\xc9AB"} result]} {set result "error: $result"}
    set after [list [lsort [info vars]] [lsort [info procs]]]
    if {$before ne $after} {append result " CHANGED"}
    log local0. "got string-tolower-1 $result"
    set before [list [lsort [info vars]] [lsort [info procs]]]
    if {[catch {string totitle "hELLO world"} result]} {set result "error: $result"}
    set after [list [lsort [info vars]] [lsort [info procs]]]
    if {$before ne $after} {append result " CHANGED"}
    log local0. "got string-totitle-1 $result"
    set before [list [lsort [info vars]] [lsort [info procs]]]
    if {[catch {string toupper "\xe9ab" 1 1} result]} {set result "error: $result"}
    set after [list [lsort [info vars]] [lsort [info procs]]]
    if {$before ne $after} {append result " CHANGED"}
    log local0. "got string-toupper-1 $result"
    set before [list [lsort [info vars]] [lsort [info procs]]]
    if {[catch {string trim "  xx  "} result]} {set result "error: $result"}
    set after [list [lsort [info vars]] [lsort [info procs]]]
    if {$before ne $after} {append result " CHANGED"}
    log local0. "got string-trim-1 $result"
    set before [list [lsort [info vars]] [lsort [info procs]]]
    if {[catch {string trimleft "xxabxx" x} result]} {set result "error: $result"}
    set after [list [lsort [info vars]] [lsort [info procs]]]
    if {$before ne $after} {append result " CHANGED"}
    log local0. "got string-trimleft-1 $result"
    set before [list [lsort [info vars]] [lsort [info procs]]]
    if {[catch {string trimright "xxabxx" x} result]} {set result "error: $result"}
    set after [list [lsort [info vars]] [lsort [info procs]]]
    if {$before ne $after} {append result " CHANGED"}
    log local0. "got string-trimright-1 $result"
    set before [list [lsort [info vars]] [lsort [info procs]]]
    if {[catch {string wordend "ab cd" 0} result]} {set result "error: $result"}
    set after [list [lsort [info vars]] [lsort [info procs]]]
    if {$before ne $after} {append result " CHANGED"}
    log local0. "got string-wordend-1 $result"
    set before [list [lsort [info vars]] [lsort [info procs]]]
    if {[catch {string wordstart "ab cd" 4} result]} {set result "error: $result"}
    set after [list [lsort [info vars]] [lsort [info procs]]]
    if {$before ne $after} {append result " CHANGED"}
    log local0. "got string-wordstart-1 $result"
    set before [list [lsort [info vars]] [lsort [info procs]]]
    if {[catch {string length -bogus x} result]} {set result "error: $result"}
    set after [list [lsort [info vars]] [lsort [info procs]]]
    if {$before ne $after} {append result " CHANGED"}
    log local0. "got string-bad-option $result"
}
}
```

## Results

### BIG-IP 21.1.0.1 build 0.0.26, TMM

- Recorded version: BIG-IP 21.1.0.1 build 0.0.26
- Recorded input channel: `tmsh load sys config merge file`, client traffic, `/var/log/ltm`
- Exit status: Not recorded
- Standard output: Not recorded
- Standard error: Not recorded
- Recorded result:

```text-visible
LOAD rc=1 01070151:3: Rule [/Common/bnc_ra] error: /Common/bnc_ra:49: error: [invalid list: unmatched open brace in list][\]
/Common/bnc_ra:74: error: [invalid index: should be integer or "end"][end+1]
/Common/bnc_ra:119: error: [command is disabled: "namespace"][namespace qualifiers ::a::b::c]
/Common/bnc_ra:124: error: [command is disabled: "namespace"][namespace tail ::a::b::c]
/Common/bnc_ra:129: error: [command is disabled: "file"][file extension /a/b.c.d]
/Common/bnc_ra:134: error: [command is disabled: "file"][file rootname /a/b.c.d]
/Common/bnc_ra:239: error: [wrong # args][string length -bogus x]

Unexpected Error: Loading configuration process failed.
REF ref concat-1 a b c
REF ref concat-2 a {b}
REF ref format-1 x-7-03.14
REF ref format-2 ⟦BYTE:E9⟧
REF ref format-3 error: bad field specifier "q"
REF ref join-1 a-b-c d
REF ref join-2⟦SPACE⟧
REF ref list-1 a {b c} {d e} \{
REF ref llength-1 3
REF ref llength-2 error: unmatched open brace in list
REF ref lindex-1 b
REF ref lindex-2⟦SPACE⟧
REF ref lindex-3 b
REF ref linsert-1 a x y b
REF ref linsert-2 error: bad index "end+1": must be integer or end?-integer?
REF ref lrange-1 b c d
REF ref lrange-2⟦SPACE⟧
REF ref lreplace-1 a x y c
REF ref lreplace-2 error: list doesn't contain element 5
REF ref split-1 a b {} c
REF ref split-2 ⟦BYTE:E9⟧ x
REF ref info-complete-1 0
REF ref info-sharedlibextension-1 .so
REF ref namespace-qualifiers-1 ::a::b
REF ref namespace-tail-1 c
REF ref file-extension-1 .d
REF ref file-rootname-1 /a/b.c
REF ref string-bytelength-1 2
REF ref string-compare-1 0
REF ref string-equal-1 1
REF ref string-first-1 3
REF ref string-index-1 b
REF ref string-last-1 1
REF ref string-length-1 2
REF ref string-map-1 1122
REF ref string-match-1 1
REF ref string-range-1 cde
REF ref string-repeat-1 ababab
REF ref string-replace-1 aXYdef
REF ref string-tolower-1 ⟦BYTE:AB⟧
REF ref string-totitle-1 Hello world
REF ref string-toupper-1 ⟦BYTE:AB⟧
REF ref string-trim-1 xx
REF ref string-trimleft-1 abxx
REF ref string-trimright-1 xxab
REF ref string-wordend-1 2
REF ref string-wordstart-1 3
REF ref string-bad-option error: wrong # args: should be "string length string"
```

`LOAD rc=<n>` is the exit status of `tmsh load sys config merge file` for the fragment above, followed by its output. `VIRTUAL rc=<n>` is the same for the virtual server that attached the rules, when one was created. `TRAFFIC` is one client command run on the traffic host (192.168.9.80) with its exit status and output. `LOG` is one `/var/log/ltm` line carrying the case tag, prefixed by the TMM thread that wrote it; syslog may collapse identical lines, so line counts are not execution counts. `TCLERR` is a `TCL error` line and `RST` a reset-cause line (`tm.rstcause.log`) for the probe virtual server or pool member from the same interval.
