rename unset del
proc p {} {
    set n 41
    puts [del n]
    puts [info exists n]
}
p
