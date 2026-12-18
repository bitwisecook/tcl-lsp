set ys {}
foreach i {1 2 3 4} {
    if {$i % 2} {lappend ys $i}
    if {$i == 2} {set ys "a b"; set n [llength $ys]}
}
