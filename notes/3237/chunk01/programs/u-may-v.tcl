if {[clock seconds]>0} {rename incr add} else {rename append add}
proc p {v} {
    set n 41
    puts [add $v 1]
    puts $n
}
p n
