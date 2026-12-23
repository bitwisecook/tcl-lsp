if {[clock seconds]>0} {rename lassign zz; rename incr lassign}
proc p {} {
    set n 41
    set 1 keep
    puts [lassign n 1]
    puts ${1}
    puts $n
}
p
