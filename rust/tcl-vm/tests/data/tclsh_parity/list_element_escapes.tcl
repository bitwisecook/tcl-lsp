# A backslash in a list element reads as in a word of the same release: up to
# 8.5 `\x` takes every hex digit and keeps the last two (#3480).
proc t {what s} {puts "$what [catch {uplevel #0 $s} r] [string length $r] $r"}
set l "a \\x4142"
t lindex {lindex $l 1}
t join {join $l -}
t foreach {set o {}; foreach x $l {append o <$x>}; set o}
t lsort {lsort $l}
t lrange {lrange $l 0 1}
t list {eval list $l}
t switch {switch B "\\x4142 {set r yes} default {set r no}"}
t switch2 {switch a "a \\x4142"}
t arrset {array set A $l; set A(a)}
t concat {concat $l}
t linsert {linsert $l 0 z}
t string {string map "B \\x4344" xB}
t surr {scan [lindex "a \\ud800" 1] %c}
t subst {subst {\x4142}}
t lassign {foreach {p q} $l break; set q}
t expr {expr {"\x4142"}}
t inlist {lsearch $l B}
if {$tcl_version > 8.4} {
t dget {dict get $l a}
t dset {dict set l b 1}
t dkeys {dict keys "\\x4142 1"}
t dfor {dict for {k v} "\\x4142 1" {set o $k}; set o}
t dmerge {dict merge $l {c 1}}
t dsurr {scan [dict get "a \\ud800" a] %c}
t dcreate {dict size "B 1 \\x4142 2"}
t inop {expr {"B" in $l}}
}
