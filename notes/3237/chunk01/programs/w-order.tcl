rename set put
interp alias {} set {} put
proc p {} {
    set n 41
    puts $n[put n 5]$n
    puts $n
}
p
