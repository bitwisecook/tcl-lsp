rename set s1
rename s1 put
interp alias {} set {} put
proc p {} {
    set n 41
    puts $n
    put n 5
    puts $n
}
p
