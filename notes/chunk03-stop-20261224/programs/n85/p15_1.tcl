proc p {} {
    set z a
    set y b
    set n 1.0
    eval {incr n}
    return "$n,$z,$y"
}
puts [catch p m]$m
