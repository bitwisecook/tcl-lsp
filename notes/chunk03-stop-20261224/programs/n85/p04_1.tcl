proc p {} {
    set z a
    set y b
    set n 1_000
    eval {incr n}
    return "$n,$z,$y"
}
puts [catch p m]$m
