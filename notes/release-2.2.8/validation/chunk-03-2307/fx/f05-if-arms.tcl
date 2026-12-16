proc p {x} {
    set r 0
    if {$x == 1} { set r 10 } elseif {$x == 2} { set r 20; incr r } else { set r 30; append r z }
}
foreach v {1 2 3} { puts [p $v] }
