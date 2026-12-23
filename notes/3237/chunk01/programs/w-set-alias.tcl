interp alias {} put {} set
proc p {} {
    set n 41
    puts [put n 5]
    puts $n
}
p
