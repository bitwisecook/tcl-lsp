if {[clock seconds]>0} {rename llength zz; rename incr llength}
proc p {v} {
    set n 41
    puts [llength $v]
    puts $n
}
p n
