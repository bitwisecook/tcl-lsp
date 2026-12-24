from h2 import *
S='''proc p {} {set v n; try {error a} on error $v {}; puts $n}
proc p {} {set v n; set n 1; try {error a} on error $v {}; puts $n}
proc p {} {set v n; set n 1; try {error a} on error "q $v" {}; puts $n}
proc p {} {set v n; set n 1; try {error a} on error [list q $v] {}; puts $n}
proc p {} {set v n; set n 1; try {error a} on error [lindex $v 0] {}; puts $n}
proc p {} {set v n; try {error a} on error [lindex $v 0] {puts [set n 5]}; set v 3}
proc p {} {set v NONE; try {error a} trap $v e {puts $e}}
proc p {} {set v NONE; try {error a} trap [list $v] e {puts $e}}
proc p {} {set v error; try {error a} on $v e {puts $e}}
proc p {} {set v 1; try {error a} on [expr {$v}] e {puts $e}}
proc p {} {set v n; foreach "q $v" {1 2} {}; puts $n}
proc p {} {set v n; foreach [list q $v] {1 2} {}; puts $n}
proc p {} {set v n; foreach [lindex $v 0] {1 2} {}; puts $n}
proc p {} {set v n; lmap [lindex $v 0] {1 2} {}; puts $n}
proc p {} {set v n; lmap "q $v" {1 2} {}; puts $n}
proc p {} {set v n; dict for "q $v" {1 2} {}; puts $n}
proc p {} {set v n; dict for [list q $v] {1 2} {}; puts $n}
proc p {} {set v n; dict map "q $v" {1 2} {}; puts $n}
proc p {} {set v n; dict filter {1 2} script "q $v" {expr 1}; puts $n}
proc p {} {set v n; dict filter {1 2} script [list q $v] {expr 1}; puts $n}
proc p {} {set v n; array set a {1 2}; array for [list q $v] a {}; puts $n}
proc p {} {set v n; array set a {1 2}; array for "q $v" a {}; puts $n}
proc p {} {set v n; foreachLine $v /etc/hostname {}; puts [string length $n]}
proc p {} {set v n; foreachLine [lindex $v 0] /etc/hostname {}; puts [string length $n]}
proc p {} {set v n; set n 1; puts [foreach "q $v" {1 2} {}]$n}
proc p {} {set v n; set n 1; puts [try {error a} on error "q $v" {}]$n}
proc p {} {set v n; set n 1; upvar 0 "$v" m; set m 4; puts $n}
proc p {} {set v n; set n 1; unset [lindex $v 0]; puts [info exists n]}
proc p {} {set v n; set n 1; foreach a($v) 5 {}; puts $a(n)}
proc p {} {set v n; set n 1; try {error 5} on error a($v) {}; puts $a(n)}
proc p {} {set v n; set v2 v; try {error 5} on error [set $v2] {}; puts $n}
proc p {} {set v n; try {error a} on error "q $v" {} finally {}; puts [info exists n]}
proc p {} {set v n; try {puts a} on error "q $v" {} finally {}; puts [info exists n]}
proc p {} {set v n; try {error a} on ok $v - on error [list $v] {puts z}; puts [info exists n]}
proc p {d} {set v n; try {error a} on error [incr d] {puts z}; puts $d}
proc p {d} {set n 1; try {error a} on error [incr n] {puts z}; puts $n}
proc p {d} {set n 1; foreach [incr n] {8 9} {puts z}; puts $n'''.split('\n')
P=[]
for s in S:
    s=s if s.endswith('}') else s+'}'
    P.append(s.replace('{d}','{{d 1}}')+'\nputs [catch p e]:$e\n')
    b=(''if 'p {}' in s else 'set d 1; ')+s.split('} {',1)[1][:-1]
    P.append(b.replace('; ','\n')+'\n')
vs=['8.6','9.1']
b=sweep([(p,v) for p in P for v in vs])
for r in b: print(r[0],r[2],repr(r[1]),r[3],r[4],r[5])
