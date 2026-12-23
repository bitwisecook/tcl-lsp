interp alias {} match {} regexp b abc
proc p {} {
    set n 41
    puts [match n]
    puts $n
}
p
