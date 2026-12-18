set ys {}
foreach i {1 2 3 4 5} {
    if {$i % 2} {lappend ys $i}
}
puts [lindex $ys 0]
puts [lindex $ys 1]
puts [lindex $ys end]
