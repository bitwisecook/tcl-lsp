rename llength ll
rename set llength
interp alias {} set {} llength
proc p {} {
    set n 41
    puts [llength n 5]
    puts $n
}
p
