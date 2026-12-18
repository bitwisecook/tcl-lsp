proc p {} {
    set x CLEAN
    upvar 0 x y
    set y [gets stdin]
    set y2 $y
    set y CLEAN
    eval $y2
}
p
