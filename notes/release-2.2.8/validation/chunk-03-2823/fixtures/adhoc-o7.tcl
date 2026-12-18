proc p {} {
    set x CLEAN
    upvar 0 x y
    set y [gets stdin]
    unset y
    set x CLEAN
    eval $x
}
p
