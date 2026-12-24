proc p {x} {
    set n 41
    if {$x} {puts $n}
    set m 1
    while {[incr m] < 4} {puts $m}
    set y [string length abc]
    puts $y
}
p 0
p 1
