### sp5
proc p {a} {set x " 5 "
set r [expr {$x eq $a}]; puts $r
if {$a ne $x} {puts yes} else {puts no}
}
p 5; p " 5 "
### strl
proc p {a} {if {[string length $a;] == 0} {return e}; return f}
puts [p {}][p b]
### fecz
proc p {} {set l "a\x1a"; foreach q $l {puts [string length $q]}; puts y}
p
### u1
proc p {} {set a 5; unset a; return [expr {$a * 0}]}
puts [catch p m]:$m
### in
proc p {} {set k "a \{ b"; if {1 in $k} {return a}; return b}
if {$tcl_version > 8.4} {puts [catch p m]:$m}
### octfold
proc p {} {set x 010; if $x==8 {puts a} else {puts b}; if $x+0==8 {puts a} else {puts b}}
p
### elif2
proc p {} {set x 1; if {$x == 2} {puts a} elseif $x==1 {puts b}; if $x {puts c}; while $x {puts d; break}}
p
### elifmf
namespace eval ::tcl::mathfunc {proc int {x} {return 7}}
proc p {} {set x 5; if int($x)==7 {puts seven} else {puts five}; if {int($x)==7} {puts seven} else {puts five}}
if {$tcl_version > 8.4} p
### condq
proc p {} {
    set x " 5 "
    if "$x==5" {puts y}
    if $x {puts z}
}
p
### nestedq
proc p {} {
    set l "a b"
    puts "x[string toupper "$l"]y[expr {"$l" eq "a b"}]"
}
p
### foreachinner
proc p {} {
    set l "a b"
    foreach x "[string toupper $l] $l" {puts $x}
    foreach x [expr {1 ? $l : ""}] {puts $x}
    foreach x [lindex {{a b} c} 0] {puts $x}
}
p
