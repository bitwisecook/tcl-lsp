set ys {}
foreach i {1 2 3} {
    if {$i == 2} {
    } else {
        lappend ys $i
    }
}
puts [llength $ys]
