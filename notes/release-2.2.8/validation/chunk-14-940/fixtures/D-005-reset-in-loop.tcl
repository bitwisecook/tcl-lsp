set ys {}
foreach i {1 2 3 4 5} {
    set ys {}
    if {$i % 2} {lappend ys $i}
    puts [llength $ys]
}
