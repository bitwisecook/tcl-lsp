proc p {x y} {
    set r 0
    if {$x} {
        switch $y { a { if {$x > 1} { set r A1 } else { set r A2 } } default { incr r 3 } }
    } else {
        set r none
    }
}
foreach {x y} {0 a 1 a 2 a 1 b 2 c} { puts [p $x $y] }
