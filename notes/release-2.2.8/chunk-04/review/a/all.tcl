### fe1
proc p {} {
    set l 5
    foreach q $l {puts <$q>}
}
p
### fe2
proc p {} {
    set l abc
    foreach q $l {puts <$q>}
    puts done
}
p
### fe3
set l abc
foreach q $l {puts <$q>}
### fe4
proc p {} {
    set l {a b}; set m 3
    foreach q $l r $m {puts <$q$r>}
}
p
### fe5
proc p {} {
    set l abc
    foreach q [list $l] {puts <$q>}
    foreach q "$l" {puts <$q>}
}
p
### fe6
proc p {} {
    set l abc; set v q
    foreach $v {1 2} {puts <$q>}
}
p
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
### space2
proc p {a} {
    set x "5\n"
    set r [expr {$a eq $x}]
    puts $r
}
p "5\n"; p 5
### hexlit
proc p {a} {
### ltstr
proc p {a} {
    set x +5
    if {$a < $x} {puts yes} else {puts no}
}
p abc; p "(a"; p ",a"; p 4
### inlist
proc p {a} {
    set x +5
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
### strl
proc p {a} {if {[string length $a;] == 0} {return e}; return f}
puts [p {}][p b]
### cz
proc p {} {
    set l "a\x1ab"
    foreach q $l {puts [string length $q]}
}
p
### cr
proc p {} {
    set l "a\rb"
    foreach q [list $l] {puts [string map {\n N \r R} $q]}
    puts [string map {\n N \r R} [expr {"a\rb"}]]
}
p
