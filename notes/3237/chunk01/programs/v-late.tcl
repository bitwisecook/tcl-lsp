proc p {v} {
    set n 41
    puts [plus $v]
}
rename incr plus
p n
