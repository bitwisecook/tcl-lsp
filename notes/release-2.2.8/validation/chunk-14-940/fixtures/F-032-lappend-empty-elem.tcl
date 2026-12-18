set ys {}
foreach i {1 2 3 4} {
    if {$i % 2} {lappend ys [list $i]} else {lappend ys {}}
}
puts [llength $ys]
