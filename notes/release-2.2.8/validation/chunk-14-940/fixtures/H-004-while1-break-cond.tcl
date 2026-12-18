proc f {} {
    set ys {}
    set i 0
    while 1 {
        incr i
        if {$i > 5} break
        if {$i % 2} {lappend ys $i}
    }
    return $ys
}
puts [f]
