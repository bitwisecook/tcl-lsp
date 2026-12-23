rename set put
interp alias {} set {} put
proc p {} {
    set a(x) 41
    puts [put a(x) 5]
    puts $a(x)
}
p
