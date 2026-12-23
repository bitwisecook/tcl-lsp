proc p {v} {
    set n 41
    plus $v
    puts $n
}
rename incr plus
p n
