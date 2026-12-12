proc p {} {
    upvar 0 x y
    set y [gets stdin]
    set x {puts clean}
    eval $y
}
p
