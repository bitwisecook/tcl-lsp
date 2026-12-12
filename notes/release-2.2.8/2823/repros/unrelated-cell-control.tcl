proc p {} {
    set x {puts clean}
    upvar 0 z y
    set y [gets stdin]
    eval $x
}
p
