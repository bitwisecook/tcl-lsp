rename set put
interp alias {} set {} put
proc p {} {
    set n 41
    set f 0
    puts [expr {$f && [put n 5]}]
    puts $n
}
p
