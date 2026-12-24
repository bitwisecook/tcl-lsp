### plus
proc p {a} {
    set x +5
    if {$a eq $x} {puts yes} else {puts no}
}
p +5; p 5
### negoct
proc p {a} {
    set x -010
    if {$a eq $x} {puts yes} else {puts no}
}
p -010; p -8
### neghex
proc p {a} {
    set x -0x10
    set r [expr {$a eq $x}]
    puts $r
}
p -0x10; p -16
### negf
proc p {a} {
    set x -1.50
    if {$a ne $x} {puts yes} else {puts no}
}
p -1.50; p -1.5
### negz
proc p {a} {
    set x -0
    if {$a eq $x} {puts yes} else {puts no}
}
p -0; p 0
### space
proc p {a} {
    set x " 5"
    if {$a eq $x} {puts yes} else {puts no}
}
p " 5"; p 5
### space2
proc p {a} {
    set x "5\n"
    set r [expr {$a eq $x}]
    puts $r
}
p "5\n"; p 5
### hexlit
proc p {a} {
    set x 0x10
    if {$a eq $x} {puts yes} else {puts no}
    set r [expr {$a eq $x}]
    puts $r
}
p 0x10; p 16
### flit
proc p {a} {
    set x 1.50; set y 1e3; set z 1.; set w .5; set o 0o17; set b 0b11; set bg 0x1FFFFFFFFFFFFFFFFFFF; set oc 010
    if {$a eq $x} {puts yes}
    if {$a eq $y} {puts yes}
    if {$a eq $z} {puts yes}
    if {$a eq $w} {puts yes}
    if {$a eq $o} {puts yes}
    if {$a eq $b} {puts yes}
    if {$a eq $bg} {puts yes}
    if {$a eq $oc} {puts yes}
    puts -
}
foreach q {1.50 1.5 1e3 1000.0 1. 1.0 .5 0.5 0o17 15 0b11 3 0x1FFFFFFFFFFFFFFFFFFF 010 8} {puts $q; p $q}
### ltstr
proc p {a} {
    set x +5
    if {$a < $x} {puts yes} else {puts no}
}
p abc; p "(a"; p ",a"; p 4
### inlist
proc p {a} {
    set x +5
    if {$x in $a} {puts yes} else {puts no}
}
if {$tcl_version > 8.4} {p +5; p 5}
### word
proc p {} {
    set x +5
    if $x==5 {puts yes} else {puts no}
    puts [expr {$x}]
    puts [expr {[string length $x]}]
}
p
### ord1
proc p {a} {
    if {$a} {set x 0x10} else {set x 010}
    set r [expr {($x + 0) < "2x"}]
    puts $r
}
p 1; p 0
### tern
proc p {c y} {
    if {$c} {set x 0x10} else {set x 010}
    set r [expr {($y ? $x + 0 : 3) eq "16"}]
    puts $r
}
p 1 1; p 0 1
