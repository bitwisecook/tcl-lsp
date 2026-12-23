rename set put
interp alias {} set {} put
proc p {} {
    set n 41
    set f [clock seconds]
    puts [expr {$f<0 ? [put n 5] : 3}]
    puts $n
}
p
