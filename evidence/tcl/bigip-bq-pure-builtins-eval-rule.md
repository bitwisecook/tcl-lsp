# Item 33: the pure-builtins rule with each call held in a variable

## Question

bigip-name-checks section 6 item 33 (issue #1712): are the 36 core builtins TMM shares with Tcl 8.4 pure under `f5-irules`? `scripts/dev/bigip-probes/suites/12-pure-builtins.tcl` run through the appliance's `tclsh8.4` prints the reference lines and the rule; a builtin is evidenced pure when each of its `got` lines matches its `ref` line.

Filed under [pure-builtins](../bigip/questions/pure-builtins.md).

## Assumptions

Run on 2026-11-28 UTC against BIG-IP 21.1.0.1 build 0.0.26, VE on `tank`, single NIC, 4 TMMs, LTM/APM/ASM provisioned. The fragment below was merged with `tmsh load sys config merge file` after every object name it uses was proved absent. A virtual server `/Common/bnc_vs` on 192.168.9.24:19912 with profiles `{ tcp {} http {} }`, SNAT automap and pool `/Common/bnc_pool` (one member, a plain HTTP/1.1 server on the traffic host that answers `backend <path> <request headers>`) then attached the rules in the order shown. Everything was deleted afterwards and proved absent; the configuration was never saved.

Because the generated rule was refused at load (literal arguments checked by the loader, disabled `namespace` and `file`), each `catch {CALL} result` was rewritten to `set s {CALL}` followed by `catch {eval $s} result`. The new variable `s` is created after the first `before` snapshot, so `concat-1` is marked ` CHANGED` by this adaptation, not by `concat`. The `REF` lines are the appliance's `tclsh8.4` (8.4.13) output; that interpreter's system encoding is iso8859-1, so its `\xe9` results are the single byte E9 where TMM logs the UTF-8 `é`.

## Script

```tcl-visible
ltm rule /Common/bnc_ra {
when HTTP_REQUEST {
    set before {}; set after {}; set result {}
    set before [list [lsort [info vars]] [lsort [info procs]]]
    set s {concat a {b c} {}}
    if {[catch {eval $s} result]} {set result "error: $result"}
    set after [list [lsort [info vars]] [lsort [info procs]]]
    if {$before ne $after} {append result " CHANGED"}
    log local0. "got concat-1 $result"
    set before [list [lsort [info vars]] [lsort [info procs]]]
    set s {concat " a " "\{b\}"}
    if {[catch {eval $s} result]} {set result "error: $result"}
    set after [list [lsort [info vars]] [lsort [info procs]]]
    if {$before ne $after} {append result " CHANGED"}
    log local0. "got concat-2 $result"
    set before [list [lsort [info vars]] [lsort [info procs]]]
    set s {format %s-%d-%05.2f x 7 3.14159}
    if {[catch {eval $s} result]} {set result "error: $result"}
    set after [list [lsort [info vars]] [lsort [info procs]]]
    if {$before ne $after} {append result " CHANGED"}
    log local0. "got format-1 $result"
    set before [list [lsort [info vars]] [lsort [info procs]]]
    set s {format %c 233}
    if {[catch {eval $s} result]} {set result "error: $result"}
    set after [list [lsort [info vars]] [lsort [info procs]]]
    if {$before ne $after} {append result " CHANGED"}
    log local0. "got format-2 $result"
    set before [list [lsort [info vars]] [lsort [info procs]]]
    set s {format %q 1}
    if {[catch {eval $s} result]} {set result "error: $result"}
    set after [list [lsort [info vars]] [lsort [info procs]]]
    if {$before ne $after} {append result " CHANGED"}
    log local0. "got format-3 $result"
    set before [list [lsort [info vars]] [lsort [info procs]]]
    set s {join {a b {c d}} -}
    if {[catch {eval $s} result]} {set result "error: $result"}
    set after [list [lsort [info vars]] [lsort [info procs]]]
    if {$before ne $after} {append result " CHANGED"}
    log local0. "got join-1 $result"
    set before [list [lsort [info vars]] [lsort [info procs]]]
    set s {join {}}
    if {[catch {eval $s} result]} {set result "error: $result"}
    set after [list [lsort [info vars]] [lsort [info procs]]]
    if {$before ne $after} {append result " CHANGED"}
    log local0. "got join-2 $result"
    set before [list [lsort [info vars]] [lsort [info procs]]]
    set s {list a {b c} "d e" \{}
    if {[catch {eval $s} result]} {set result "error: $result"}
    set after [list [lsort [info vars]] [lsort [info procs]]]
    if {$before ne $after} {append result " CHANGED"}
    log local0. "got list-1 $result"
    set before [list [lsort [info vars]] [lsort [info procs]]]
    set s {llength {a {b c} d}}
    if {[catch {eval $s} result]} {set result "error: $result"}
    set after [list [lsort [info vars]] [lsort [info procs]]]
    if {$before ne $after} {append result " CHANGED"}
    log local0. "got llength-1 $result"
    set before [list [lsort [info vars]] [lsort [info procs]]]
    set s {llength "a \{"}
    if {[catch {eval $s} result]} {set result "error: $result"}
    set after [list [lsort [info vars]] [lsort [info procs]]]
    if {$before ne $after} {append result " CHANGED"}
    log local0. "got llength-2 $result"
    set before [list [lsort [info vars]] [lsort [info procs]]]
    set s {lindex {a b c} end-1}
    if {[catch {eval $s} result]} {set result "error: $result"}
    set after [list [lsort [info vars]] [lsort [info procs]]]
    if {$before ne $after} {append result " CHANGED"}
    log local0. "got lindex-1 $result"
    set before [list [lsort [info vars]] [lsort [info procs]]]
    set s {lindex {a b c} 5}
    if {[catch {eval $s} result]} {set result "error: $result"}
    set after [list [lsort [info vars]] [lsort [info procs]]]
    if {$before ne $after} {append result " CHANGED"}
    log local0. "got lindex-2 $result"
    set before [list [lsort [info vars]] [lsort [info procs]]]
    set s {lindex {a {b c}} 1 0}
    if {[catch {eval $s} result]} {set result "error: $result"}
    set after [list [lsort [info vars]] [lsort [info procs]]]
    if {$before ne $after} {append result " CHANGED"}
    log local0. "got lindex-3 $result"
    set before [list [lsort [info vars]] [lsort [info procs]]]
    set s {linsert {a b} 1 x y}
    if {[catch {eval $s} result]} {set result "error: $result"}
    set after [list [lsort [info vars]] [lsort [info procs]]]
    if {$before ne $after} {append result " CHANGED"}
    log local0. "got linsert-1 $result"
    set before [list [lsort [info vars]] [lsort [info procs]]]
    set s {linsert {a b} end+1 x}
    if {[catch {eval $s} result]} {set result "error: $result"}
    set after [list [lsort [info vars]] [lsort [info procs]]]
    if {$before ne $after} {append result " CHANGED"}
    log local0. "got linsert-2 $result"
    set before [list [lsort [info vars]] [lsort [info procs]]]
    set s {lrange {a b c d} 1 end}
    if {[catch {eval $s} result]} {set result "error: $result"}
    set after [list [lsort [info vars]] [lsort [info procs]]]
    if {$before ne $after} {append result " CHANGED"}
    log local0. "got lrange-1 $result"
    set before [list [lsort [info vars]] [lsort [info procs]]]
    set s {lrange {a b} 3 1}
    if {[catch {eval $s} result]} {set result "error: $result"}
    set after [list [lsort [info vars]] [lsort [info procs]]]
    if {$before ne $after} {append result " CHANGED"}
    log local0. "got lrange-2 $result"
    set before [list [lsort [info vars]] [lsort [info procs]]]
    set s {lreplace {a b c} 1 1 x y}
    if {[catch {eval $s} result]} {set result "error: $result"}
    set after [list [lsort [info vars]] [lsort [info procs]]]
    if {$before ne $after} {append result " CHANGED"}
    log local0. "got lreplace-1 $result"
    set before [list [lsort [info vars]] [lsort [info procs]]]
    set s {lreplace {a b c} 5 6}
    if {[catch {eval $s} result]} {set result "error: $result"}
    set after [list [lsort [info vars]] [lsort [info procs]]]
    if {$before ne $after} {append result " CHANGED"}
    log local0. "got lreplace-2 $result"
    set before [list [lsort [info vars]] [lsort [info procs]]]
    set s {split a.b..c .}
    if {[catch {eval $s} result]} {set result "error: $result"}
    set after [list [lsort [info vars]] [lsort [info procs]]]
    if {$before ne $after} {append result " CHANGED"}
    log local0. "got split-1 $result"
    set before [list [lsort [info vars]] [lsort [info procs]]]
    set s {split "\xe9x" {}}
    if {[catch {eval $s} result]} {set result "error: $result"}
    set after [list [lsort [info vars]] [lsort [info procs]]]
    if {$before ne $after} {append result " CHANGED"}
    log local0. "got split-2 $result"
    set before [list [lsort [info vars]] [lsort [info procs]]]
    set s {info complete "set x \{"}
    if {[catch {eval $s} result]} {set result "error: $result"}
    set after [list [lsort [info vars]] [lsort [info procs]]]
    if {$before ne $after} {append result " CHANGED"}
    log local0. "got info-complete-1 $result"
    set before [list [lsort [info vars]] [lsort [info procs]]]
    set s {info sharedlibextension}
    if {[catch {eval $s} result]} {set result "error: $result"}
    set after [list [lsort [info vars]] [lsort [info procs]]]
    if {$before ne $after} {append result " CHANGED"}
    log local0. "got info-sharedlibextension-1 $result"
    set before [list [lsort [info vars]] [lsort [info procs]]]
    set s {namespace qualifiers ::a::b::c}
    if {[catch {eval $s} result]} {set result "error: $result"}
    set after [list [lsort [info vars]] [lsort [info procs]]]
    if {$before ne $after} {append result " CHANGED"}
    log local0. "got namespace-qualifiers-1 $result"
    set before [list [lsort [info vars]] [lsort [info procs]]]
    set s {namespace tail ::a::b::c}
    if {[catch {eval $s} result]} {set result "error: $result"}
    set after [list [lsort [info vars]] [lsort [info procs]]]
    if {$before ne $after} {append result " CHANGED"}
    log local0. "got namespace-tail-1 $result"
    set before [list [lsort [info vars]] [lsort [info procs]]]
    set s {file extension /a/b.c.d}
    if {[catch {eval $s} result]} {set result "error: $result"}
    set after [list [lsort [info vars]] [lsort [info procs]]]
    if {$before ne $after} {append result " CHANGED"}
    log local0. "got file-extension-1 $result"
    set before [list [lsort [info vars]] [lsort [info procs]]]
    set s {file rootname /a/b.c.d}
    if {[catch {eval $s} result]} {set result "error: $result"}
    set after [list [lsort [info vars]] [lsort [info procs]]]
    if {$before ne $after} {append result " CHANGED"}
    log local0. "got file-rootname-1 $result"
    set before [list [lsort [info vars]] [lsort [info procs]]]
    set s {string bytelength "\xe9"}
    if {[catch {eval $s} result]} {set result "error: $result"}
    set after [list [lsort [info vars]] [lsort [info procs]]]
    if {$before ne $after} {append result " CHANGED"}
    log local0. "got string-bytelength-1 $result"
    set before [list [lsort [info vars]] [lsort [info procs]]]
    set s {string compare -nocase -length 2 ABc abd}
    if {[catch {eval $s} result]} {set result "error: $result"}
    set after [list [lsort [info vars]] [lsort [info procs]]]
    if {$before ne $after} {append result " CHANGED"}
    log local0. "got string-compare-1 $result"
    set before [list [lsort [info vars]] [lsort [info procs]]]
    set s {string equal -nocase A a}
    if {[catch {eval $s} result]} {set result "error: $result"}
    set after [list [lsort [info vars]] [lsort [info procs]]]
    if {$before ne $after} {append result " CHANGED"}
    log local0. "got string-equal-1 $result"
    set before [list [lsort [info vars]] [lsort [info procs]]]
    set s {string first b abcb 2}
    if {[catch {eval $s} result]} {set result "error: $result"}
    set after [list [lsort [info vars]] [lsort [info procs]]]
    if {$before ne $after} {append result " CHANGED"}
    log local0. "got string-first-1 $result"
    set before [list [lsort [info vars]] [lsort [info procs]]]
    set s {string index abc end-1}
    if {[catch {eval $s} result]} {set result "error: $result"}
    set after [list [lsort [info vars]] [lsort [info procs]]]
    if {$before ne $after} {append result " CHANGED"}
    log local0. "got string-index-1 $result"
    set before [list [lsort [info vars]] [lsort [info procs]]]
    set s {string last b abcb 2}
    if {[catch {eval $s} result]} {set result "error: $result"}
    set after [list [lsort [info vars]] [lsort [info procs]]]
    if {$before ne $after} {append result " CHANGED"}
    log local0. "got string-last-1 $result"
    set before [list [lsort [info vars]] [lsort [info procs]]]
    set s {string length "\xe9x"}
    if {[catch {eval $s} result]} {set result "error: $result"}
    set after [list [lsort [info vars]] [lsort [info procs]]]
    if {$before ne $after} {append result " CHANGED"}
    log local0. "got string-length-1 $result"
    set before [list [lsort [info vars]] [lsort [info procs]]]
    set s {string map -nocase {A 1 b 2} aAbB}
    if {[catch {eval $s} result]} {set result "error: $result"}
    set after [list [lsort [info vars]] [lsort [info procs]]]
    if {$before ne $after} {append result " CHANGED"}
    log local0. "got string-map-1 $result"
    set before [list [lsort [info vars]] [lsort [info procs]]]
    set s {string match -nocase {[a-c]*} Bx}
    if {[catch {eval $s} result]} {set result "error: $result"}
    set after [list [lsort [info vars]] [lsort [info procs]]]
    if {$before ne $after} {append result " CHANGED"}
    log local0. "got string-match-1 $result"
    set before [list [lsort [info vars]] [lsort [info procs]]]
    set s {string range abcdef 2 end-1}
    if {[catch {eval $s} result]} {set result "error: $result"}
    set after [list [lsort [info vars]] [lsort [info procs]]]
    if {$before ne $after} {append result " CHANGED"}
    log local0. "got string-range-1 $result"
    set before [list [lsort [info vars]] [lsort [info procs]]]
    set s {string repeat ab 3}
    if {[catch {eval $s} result]} {set result "error: $result"}
    set after [list [lsort [info vars]] [lsort [info procs]]]
    if {$before ne $after} {append result " CHANGED"}
    log local0. "got string-repeat-1 $result"
    set before [list [lsort [info vars]] [lsort [info procs]]]
    set s {string replace abcdef 1 2 XY}
    if {[catch {eval $s} result]} {set result "error: $result"}
    set after [list [lsort [info vars]] [lsort [info procs]]]
    if {$before ne $after} {append result " CHANGED"}
    log local0. "got string-replace-1 $result"
    set before [list [lsort [info vars]] [lsort [info procs]]]
    set s {string tolower "\xc9AB"}
    if {[catch {eval $s} result]} {set result "error: $result"}
    set after [list [lsort [info vars]] [lsort [info procs]]]
    if {$before ne $after} {append result " CHANGED"}
    log local0. "got string-tolower-1 $result"
    set before [list [lsort [info vars]] [lsort [info procs]]]
    set s {string totitle "hELLO world"}
    if {[catch {eval $s} result]} {set result "error: $result"}
    set after [list [lsort [info vars]] [lsort [info procs]]]
    if {$before ne $after} {append result " CHANGED"}
    log local0. "got string-totitle-1 $result"
    set before [list [lsort [info vars]] [lsort [info procs]]]
    set s {string toupper "\xe9ab" 1 1}
    if {[catch {eval $s} result]} {set result "error: $result"}
    set after [list [lsort [info vars]] [lsort [info procs]]]
    if {$before ne $after} {append result " CHANGED"}
    log local0. "got string-toupper-1 $result"
    set before [list [lsort [info vars]] [lsort [info procs]]]
    set s {string trim "  xx  "}
    if {[catch {eval $s} result]} {set result "error: $result"}
    set after [list [lsort [info vars]] [lsort [info procs]]]
    if {$before ne $after} {append result " CHANGED"}
    log local0. "got string-trim-1 $result"
    set before [list [lsort [info vars]] [lsort [info procs]]]
    set s {string trimleft "xxabxx" x}
    if {[catch {eval $s} result]} {set result "error: $result"}
    set after [list [lsort [info vars]] [lsort [info procs]]]
    if {$before ne $after} {append result " CHANGED"}
    log local0. "got string-trimleft-1 $result"
    set before [list [lsort [info vars]] [lsort [info procs]]]
    set s {string trimright "xxabxx" x}
    if {[catch {eval $s} result]} {set result "error: $result"}
    set after [list [lsort [info vars]] [lsort [info procs]]]
    if {$before ne $after} {append result " CHANGED"}
    log local0. "got string-trimright-1 $result"
    set before [list [lsort [info vars]] [lsort [info procs]]]
    set s {string wordend "ab cd" 0}
    if {[catch {eval $s} result]} {set result "error: $result"}
    set after [list [lsort [info vars]] [lsort [info procs]]]
    if {$before ne $after} {append result " CHANGED"}
    log local0. "got string-wordend-1 $result"
    set before [list [lsort [info vars]] [lsort [info procs]]]
    set s {string wordstart "ab cd" 4}
    if {[catch {eval $s} result]} {set result "error: $result"}
    set after [list [lsort [info vars]] [lsort [info procs]]]
    if {$before ne $after} {append result " CHANGED"}
    log local0. "got string-wordstart-1 $result"
    set before [list [lsort [info vars]] [lsort [info procs]]]
    set s {string length -bogus x}
    if {[catch {eval $s} result]} {set result "error: $result"}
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
LOAD rc=0
VIRTUAL rc=0
TRAFFIC rc=0 $ curl -sS -m5 -w ' HTTP=%{http_code}\n' http://192.168.9.24:19912/x
backend /x Host=192.168.9.24:19912|User-Agent=curl/8.18.0|Accept=*/*
 HTTP=200
LOG tmm[3744] got concat-1 a b c CHANGED
LOG tmm[3744] got concat-2 a {b}
LOG tmm[3744] got format-1 x-7-03.14
LOG tmm[3744] got format-2 é
LOG tmm[3744] got format-3 error: bad field specifier "q"
LOG tmm[3744] got join-1 a-b-c d
LOG tmm[3744] got join-2⟦SPACE⟧
LOG tmm[3744] got list-1 a {b c} {d e} \{
LOG tmm[3744] got llength-1 3
LOG tmm[3744] got llength-2 error: unmatched open brace in list
LOG tmm[3744] got lindex-1 b
LOG tmm[3744] got lindex-2⟦SPACE⟧
LOG tmm[3744] got lindex-3 b
LOG tmm[3744] got linsert-1 a x y b
LOG tmm[3744] got linsert-2 error: bad index "end+1": must be integer or end?-integer?
LOG tmm[3744] got lrange-1 b c d
LOG tmm[3744] got lrange-2⟦SPACE⟧
LOG tmm[3744] got lreplace-1 a x y c
LOG tmm[3744] got lreplace-2 error: list doesn't contain element 5
LOG tmm[3744] got split-1 a b {} c
LOG tmm[3744] got split-2 é x
LOG tmm[3744] got info-complete-1 0
LOG tmm[3744] got info-sharedlibextension-1⟦SPACE⟧
LOG tmm[3744] got namespace-qualifiers-1 ::a::b
LOG tmm[3744] got namespace-tail-1 c
LOG tmm[3744] got file-extension-1 error: invalid command name "file"
LOG tmm[3744] got file-rootname-1 error: invalid command name "file"
LOG tmm[3744] got string-bytelength-1 2
LOG tmm[3744] got string-compare-1 0
LOG tmm[3744] got string-equal-1 1
LOG tmm[3744] got string-first-1 3
LOG tmm[3744] got string-index-1 b
LOG tmm[3744] got string-last-1 1
LOG tmm[3744] got string-length-1 2
LOG tmm[3744] got string-map-1 1122
LOG tmm[3744] got string-match-1 1
LOG tmm[3744] got string-range-1 cde
LOG tmm[3744] got string-repeat-1 ababab
LOG tmm[3744] got string-replace-1 aXYdef
LOG tmm[3744] got string-tolower-1 éab
LOG tmm[3744] got string-totitle-1 Hello world
LOG tmm[3744] got string-toupper-1 éAb
LOG tmm[3744] got string-trim-1 xx
LOG tmm[3744] got string-trimleft-1 abxx
LOG tmm[3744] got string-trimright-1 xxab
LOG tmm[3744] got string-wordend-1 2
LOG tmm[3744] got string-wordstart-1 3
LOG tmm[3744] got string-bad-option error: wrong # args: should be "string length string"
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
