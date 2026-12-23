rename lassign zz
if {[clock seconds]>0} {rename incr lassign} else {rename append lassign}
proc p {} {
    set n 41
    set 1 keep
    puts [lassign n 1]
    puts ${1}
    puts $n
}
p
