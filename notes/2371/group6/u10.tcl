set g 1
proc p {} {
    global g
    unset g
    puts $g
}
p
