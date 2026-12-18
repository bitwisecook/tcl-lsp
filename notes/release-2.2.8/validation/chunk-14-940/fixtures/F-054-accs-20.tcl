set a0 {}
set a1 {}
set a2 {}
set a3 {}
set a4 {}
set a5 {}
set a6 {}
set a7 {}
set a8 {}
set a9 {}
set a10 {}
set a11 {}
set a12 {}
set a13 {}
set a14 {}
set a15 {}
set a16 {}
set a17 {}
set a18 {}
set a19 {}
foreach i {1 2 3} {
    if {$i == 0} {lappend a0 $i}
    if {$i == 1} {lappend a1 $i}
    if {$i == 2} {lappend a2 $i}
    if {$i == 3} {lappend a3 $i}
    if {$i == 0} {lappend a4 $i}
    if {$i == 1} {lappend a5 $i}
    if {$i == 2} {lappend a6 $i}
    if {$i == 3} {lappend a7 $i}
    if {$i == 0} {lappend a8 $i}
    if {$i == 1} {lappend a9 $i}
    if {$i == 2} {lappend a10 $i}
    if {$i == 3} {lappend a11 $i}
    if {$i == 0} {lappend a12 $i}
    if {$i == 1} {lappend a13 $i}
    if {$i == 2} {lappend a14 $i}
    if {$i == 3} {lappend a15 $i}
    if {$i == 0} {lappend a16 $i}
    if {$i == 1} {lappend a17 $i}
    if {$i == 2} {lappend a18 $i}
    if {$i == 3} {lappend a19 $i}
}
puts [llength $a0]
