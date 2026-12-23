set c add
rename incr $c
proc p {} {
    set n 41
    puts [add n]
    puts $n
}
p
