rename incr plus
rename plus add
proc p {} {
    set n 41
    if {[clock seconds]>0} {add n}
    puts $n
}
p
