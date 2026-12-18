proc p {} {
    set x clean
    upvar 0 x y
    set y [gets stdin]
    socket $x 80
}
p
