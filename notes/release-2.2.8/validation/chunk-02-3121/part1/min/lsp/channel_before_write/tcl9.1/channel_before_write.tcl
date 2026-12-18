proc p {} {
    while {[chan configure $s -connecting]} {
        update
    }
}
p
