rename set s1
rename s1 s2
interp alias {} set {} s2
proc p {} {
    s2 n 41
    puts [s2 n]
}
p
