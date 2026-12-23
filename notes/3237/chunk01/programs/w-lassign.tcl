rename lassign la
proc p {} {
    set n 41
    puts [la {7 8} n m]
    puts $n$m
}
p
