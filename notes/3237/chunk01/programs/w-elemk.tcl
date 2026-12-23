rename set put
interp alias {} set {} put
proc p {} {
    set a(x) 41
    set k x
    puts [put a($k) 5]
    puts $a(x)
}
p
