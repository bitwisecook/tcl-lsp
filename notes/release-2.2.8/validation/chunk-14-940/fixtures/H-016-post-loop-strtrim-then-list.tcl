set ys {}
foreach i {1 2 3} {
    if {$i % 2} {lappend ys $i}
}
set ys [string trim $ys]
puts [lindex $ys 0]
