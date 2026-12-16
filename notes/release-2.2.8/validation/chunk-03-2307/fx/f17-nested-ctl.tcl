proc p {x} {
    set r 0
    if {$x} {
        set t 1
        set t 2
        incr r $t
    } else {
        set r 7
    }
}
puts [p 1][p 0]
proc q {x} { if {$x} { set r 1 } ; set r 2 }
puts [q 1]
