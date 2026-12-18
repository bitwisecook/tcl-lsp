set ys {}
foreach i {1 2 3 4 5} {
    if {$i % 2} {lappend ys $i}
}
puts [expr {[llength $ys] > 2 ? "many" : "few"}]
