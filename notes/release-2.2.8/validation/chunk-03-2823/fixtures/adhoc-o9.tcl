proc p {} {
    set x CLEAN
    upvar 0 x y
    set y [gets stdin]
    set y [list CLEAN]
    eval $x
}
p
