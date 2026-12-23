if {[clock seconds]>0} {rename regexp add} else {rename string add}
proc p {} {
    set n 41
    puts [add b abc n]
    puts $n
}
p
