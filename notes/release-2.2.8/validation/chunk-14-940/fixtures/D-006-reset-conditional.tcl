set ys {}
foreach i {1 2 3 4 5} {
    if {$i % 2} {lappend ys $i}
    if {$i == 4} {set ys {}}
}
puts [llength $ys]
