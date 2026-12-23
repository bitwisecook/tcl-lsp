rename incr plus
interp alias {} bump {} plus n
proc p {} {
    set n 41
    bump
    puts $n
}
p
