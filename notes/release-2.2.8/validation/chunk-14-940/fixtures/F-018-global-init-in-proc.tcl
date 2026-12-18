proc f {} {
    global ys
    set ys {}
    foreach i {1 2 3} {
        if {$i % 2} {lappend ys $i}
    }
    puts [llength $ys]
}
f
