rename incr plus
proc p {v} {
    set n 41
    if {[plus $v] == 42} {puts yes} else {puts no}
}
p n
