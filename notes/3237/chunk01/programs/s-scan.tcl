rename scan sc
rename incr scan
proc p {} {
    set n 41
    puts [scan n 1]
    puts $n
}
p
