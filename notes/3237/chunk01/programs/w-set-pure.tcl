rename set put
proc p {} {
    put n 41
    puts [put n 5]
    puts $n
}
p
