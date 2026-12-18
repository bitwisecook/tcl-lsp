proc p {} {
    set x clean
    upvar 0 x y
    set y [gets stdin]
    interp eval {} $x
}
p
