set ys {}
foreach i {1 2 3} {
    unset -nocomplain ys
    if {$i % 2} {lappend ys $i}
}
puts [info exists ys]
