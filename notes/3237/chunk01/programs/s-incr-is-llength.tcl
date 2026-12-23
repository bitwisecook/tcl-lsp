rename incr i
rename llength incr
proc p {} {
    set n 41
    puts [incr n]
    puts $n
}
p
