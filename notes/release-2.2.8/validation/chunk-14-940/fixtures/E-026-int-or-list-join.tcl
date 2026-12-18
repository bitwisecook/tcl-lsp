set ys {}
foreach i {1 2 3} {
    if {$i % 2} {lappend ys $i}
    if {$i == 2} {set ys [expr {$i * 2}]}
}
puts [llength $ys]
