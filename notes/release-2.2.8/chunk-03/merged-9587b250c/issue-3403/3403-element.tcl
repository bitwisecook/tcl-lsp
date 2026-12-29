proc p {} {
    set k(a) 0
    array set k {a 1}
    puts $k(a)
}
p
