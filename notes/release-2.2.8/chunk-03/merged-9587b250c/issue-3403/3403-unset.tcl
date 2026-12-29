proc p {} {
    set k 1
    unset k
    array set k {a 1}
    puts $k(a)
}
p
