proc q {} {
    set x 1
    set y [expr {$x + [incr x] + $x}]
    return $y
}
puts [q]
