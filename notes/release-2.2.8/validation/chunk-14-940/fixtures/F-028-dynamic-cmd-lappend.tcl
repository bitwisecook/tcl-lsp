set ys {}
foreach i {1 2 3 4} {
    if {$i % 2} {set cmd lappend; $cmd ys $i}
}
puts [llength $ys]
