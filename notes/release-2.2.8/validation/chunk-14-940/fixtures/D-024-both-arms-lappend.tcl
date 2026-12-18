set ys {}
foreach i {1 2 3 4 5} {
    if {$i % 2} {lappend ys $i} else {lappend ys [list $i]}
}
puts [llength $ys]
