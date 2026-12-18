set ys {}
foreach i {1 2 3 4} {
    if {[lindex $ys 0] ne $i} {lappend ys $i}
}
puts [llength $ys]
