proc p {a b c} {
    set r 0
    if {$a} {
        switch -- $b {
            x { if {$c} { set r X1 } else { incr r 100 } }
            y - z { set r YZ }
            default { lappend r d }
        }
    } elseif {$c} { set r C } else { set r E }
}
foreach {a b c} {1 x 1 1 x 0 1 y 0 1 z 1 1 w 0 0 x 1 0 x 0} { puts [p $a $b $c] }
