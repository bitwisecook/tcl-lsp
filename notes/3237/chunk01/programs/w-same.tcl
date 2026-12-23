rename set tmp
interp alias {} set {} tmp
proc p {} {
    set n 41
    puts [rename regexp match][match b abc n]
    puts $n
}
p
