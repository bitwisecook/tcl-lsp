set ys {}
foreach i {1 2 3} {
    if {$i % 2} {lappend ys $i} else {set ys "s$i"}
}
puts $ys
