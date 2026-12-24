proc bump {v} {upvar 1 $v x; incr x 2147483647}
proc p {} {
    set z a
    set y b
    set n 1
    bump n
    set m $n
    return $n,$z,$y
}
puts [p]
