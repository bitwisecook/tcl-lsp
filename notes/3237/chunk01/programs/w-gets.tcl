rename gets g
proc p {} {
    set n 41
    set f [open [info script]]
    puts [g $f n]
    close $f
    puts $n
}
p
