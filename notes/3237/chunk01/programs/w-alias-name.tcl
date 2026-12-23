interp alias {} five {} set n 5
proc p {} {
    set n 41
    puts [five]
    puts $n
}
p
