rename unset del
proc p {v} {
    set n 41
    puts [del $v]
    puts [info exists n]
}
p n
