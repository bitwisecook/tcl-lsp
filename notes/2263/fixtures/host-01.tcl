proc p {} {
    set x 1
    puts [unset x]
    puts $x
}
p
