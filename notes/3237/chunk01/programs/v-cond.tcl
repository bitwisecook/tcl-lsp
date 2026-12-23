rename incr plus
proc p {v} {
    set n 41
    if {[plus $v] > 1} {puts yes}
}
p n
