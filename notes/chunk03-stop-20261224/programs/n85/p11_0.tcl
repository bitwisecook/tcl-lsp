proc p {} {
    set z a
    set y b
    set n 017777777777
    eval {incr n 2147483647}
    return "$n,$z,$y"
}
puts [catch p m]$m
