rename incr plus
proc p {v} {
    set n 41
    return [plus $v]
}
puts [p n]
