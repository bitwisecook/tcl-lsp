set ys [list 1]
foreach i {1 2 3} {
    if {$i % 2} {lappend ys $i}
}
foreach i {1 2 3} {
    if {$i % 2} {lappend ys $i}
}
puts [llength $ys]
