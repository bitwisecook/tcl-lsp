"""Review findings A1-A6, B1-B4."""
B={'incr1':'incr t [set $v]','incr2':'incr t 1[foreach $v 77 {}]','incr3':'incr t [unset $v]1','incr4':'incr t [incr $v]','sw1':'switch [set $v] {41 {puts yes}}','sw2':'switch [foreach $v 77 {}] {"" {puts $n}}','sw3':'switch [unset $v] {"" {puts $t}}','sw4':'switch [upvar 0 $v m] {"" {set m 7}}','sw5':'switch x[incr $v] {x42 {puts two}}',
'ex1':'if {"[set $v]" eq "41"} {puts y}','ex2':'if {0} {} elseif {"[set $v]" eq "41"} {puts y}','ex3':'while {"x[foreach $v 77 {}]" ne "x"} {}','ex4':'set r [expr {"[set $v]" + 1}]; puts $r','ex5':'expr {"[set $v]" + 1}','ex6':'if {[string length "[foreach $v 77 {}]"] == 0} {puts e}','ex7':'puts [expr {"[incr $v]" eq "42" ? "a[set $v]" : "b"}]','ex8':'for {set i 0} {"[incr $v]" < 44} {} {incr i}',
'lv0':'upvar $lev $v m; set m 7','lv1':'upvar $lev n m; set m 7','lv2':'upvar $lev n m; puts [info exists m]','un1':'unset -nocomplain $v; set n 2','as1':'catch {array set $v {a 1}} e; puts $e',
'try1':'try {error a} on error $v {}; puts [catch {foo x}]','try2':'try {error a} on error [lindex $names 0] {}','try3':'set v2 v; try {error 5} on error [set $v2] {}','try4':'try {error a b {X Y}} trap X $v {}','try5':'try {error a} on error [list $v] {}',
'up1':'upvar 0 a($t) m; set m 1','up2':'upvar 0 ::g::$v m; catch {set m 1}','df':'dict filter {a b} script {k w} {expr 1}'}
A={'read':'puts "$n $n"','info':'puts [info exists n]','reset':'set n 5; puts $n','vset':'set v 5; puts "$v [info exists n]"','vget':'puts $v; set v 6; puts $v$t','none':''}
for b,c in B.items():
    for a,x in A.items():
        open(f'p5/{b}_{a}_p.tcl','w').write(f'proc p {{names}} {{\nset lev 0\nset t 0\nset v n\nset n 41\n{c}\n{x}\n}}\nputs [catch {{p {{n q}}}} e]\nputs $e\n')
        open(f'p5/{b}_{a}_q.tcl','w').write(f'proc p {{v names lev}} {{\nset t 0\nset n 41\n{c}\n{x}\n}}\nputs [catch {{p n {{n q}} 0}} e]\nputs $e\n')
        open(f'p5/{b}_{a}_t.tcl','w').write(f'set names {{n q}}\nset lev 0\nset t 0\nset v n\nset n 41\n{c}\n{x}\n')
