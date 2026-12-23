proc p {} {
    set n 41
    set f 0
    puts [expr {$f && [set n 5]}]
    puts $n
}
p
