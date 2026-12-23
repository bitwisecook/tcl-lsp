rename incr t
rename append incr
rename t append
proc p {} {
    set n 41
    set m 1
    incr n 3
    append m 3
    puts $n,$m
}
p
