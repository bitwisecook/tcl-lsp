rename set put
interp alias {} set {} put
proc p {} {
    set n 41
    puts [put n 5]
    set n 6
    puts $n
}
p
