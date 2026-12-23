rename incr plus
proc p {v} {
    set a(x) 41
    puts [plus a($v)]
}
p x
