proc f {} {
    set ys {}
    while 1 {
        if {[llength $ys] > 2} break
        lappend ys x
    }
    return $ys
}
puts [f]
