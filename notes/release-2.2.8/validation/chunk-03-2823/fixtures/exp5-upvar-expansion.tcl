proc p {} {
    set x {puts clean}
    upvar 0 {*}{x y}
    set y [gets stdin]
    eval $x
}
p
