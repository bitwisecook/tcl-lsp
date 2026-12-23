rename lassign saved_lassign
rename incr lassign
proc p {} {
    set n 41
    set 1 keep
    lassign n 1
    puts ${1}
    puts $n
}
p
