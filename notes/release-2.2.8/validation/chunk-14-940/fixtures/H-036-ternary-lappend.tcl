set ys {}
foreach i {1 2 3} {
    expr {$i % 2 ? [lappend ys $i] : 0}
}
puts [llength $ys]
