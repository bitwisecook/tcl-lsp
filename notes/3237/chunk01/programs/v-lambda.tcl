rename incr plus
proc p {} {
    set n 41
    set l [list a b]
    foreach v {n} {puts [plus $v]}
}
p
