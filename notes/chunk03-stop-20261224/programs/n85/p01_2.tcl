proc p {} {
    set z a
    set y b
    set n 0b1
    eval {set n [expr {$n * 3}]}
    return "$n,$z,$y"
}
puts [catch p m]$m
