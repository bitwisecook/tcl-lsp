rename lassign saved
rename incr lassign
proc p {} {
    set n 41
    puts [lassign n]
    puts $n
}
p
