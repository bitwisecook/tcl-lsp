proc p {} {
    set a(k) 1
    set y [expr {[set a(j) 2] + $a(j)}]
    puts $y
}
p
