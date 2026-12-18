proc p {} {
    set x clean
    upvar 0 x y
    set y [gets stdin]
    puts $x
}
p
