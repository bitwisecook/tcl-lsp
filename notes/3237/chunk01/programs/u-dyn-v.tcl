set c add
rename incr $c
proc p {v} {
    set n 41
    puts [add $v]
    puts $n
}
p n
