rename unset u1
rename u1 del
proc p {} {
    set n 41
    set m 3
    del n
    puts [info exists n]$m
}
p
