rename incr plus
proc p {v} {
    set n 41
    puts [expr {[plus $v] + 1}]
}
p n
