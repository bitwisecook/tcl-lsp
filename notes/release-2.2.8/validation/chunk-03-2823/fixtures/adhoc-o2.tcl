proc p {} {
    set x CLEAN
    upvar 0 x y
    set x [gets stdin]
    set y CLEAN
    eval $x
}
p
