proc p {v} {
    set n 41
    puts [rename incr plus][plus $v]
    rename plus incr
}
p n
