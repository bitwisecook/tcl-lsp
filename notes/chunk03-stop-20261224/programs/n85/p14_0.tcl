proc p {} {
    set z a
    set y b
    set n 0x
    eval {incr n 2147483647}
    return "$n,$z,$y"
}
puts [catch p m]$m
