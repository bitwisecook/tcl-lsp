if {[clock seconds]>0} {rename incr add} else {rename append add}
proc p {} {
    set n 41
    add n 1
    puts $n
}
p
