set ys {}
upvar 0 ys alias
foreach i {1 2 3} {
    if {$i % 2} {lappend alias $i}
}
puts [llength $ys]
