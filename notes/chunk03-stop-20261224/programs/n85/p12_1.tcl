proc p {} {
    set z a
    set y b
    set n 9223372036854775807
    eval {incr n}
    return "$n,$z,$y"
}
puts [catch p m]$m
