proc p {} {
    set x CLEAN
    upvar 0 x y
    set y [gets stdin]
    set y CLEAN
    eval $y
}
p
