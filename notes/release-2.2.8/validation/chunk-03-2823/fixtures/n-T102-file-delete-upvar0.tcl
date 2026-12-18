proc p {} {
    set x clean
    upvar 0 x y
    set y [gets stdin]
    file delete $x
}
p
