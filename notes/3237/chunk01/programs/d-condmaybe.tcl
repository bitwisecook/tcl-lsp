if {[clock seconds]>0} {rename incr plus; rename plus add} else {proc add {v} {}}
proc p {} {
    set n 41
    add n
    puts $n
}
p
