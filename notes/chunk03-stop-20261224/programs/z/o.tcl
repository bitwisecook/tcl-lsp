proc p {} {
    set c {set x 3; set y 4}
    eval $c
    puts $x
    puts [expr {$y + 1}]
}
p
