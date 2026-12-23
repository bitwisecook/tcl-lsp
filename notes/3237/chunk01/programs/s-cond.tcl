rename lassign saved_lassign
rename incr lassign
proc p {} {
    set n 41
    set 1 keep
    if {[lassign n 1] > 3} {puts ${1}}
    puts $n
}
p
