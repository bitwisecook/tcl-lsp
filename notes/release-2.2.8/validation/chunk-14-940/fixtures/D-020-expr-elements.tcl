set ys {}
foreach i {1 2 3 4 5} {
    if {$i % 2} {lappend ys [expr {$i * 2}]}
}
puts [lindex $ys 0]
