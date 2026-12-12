proc p {} {
    set x {puts clean}
    upvar 0 x y
    eval $x
    set y [gets stdin]
}
p
