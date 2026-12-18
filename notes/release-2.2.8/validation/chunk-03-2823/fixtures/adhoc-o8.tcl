proc p {} {
    set x CLEAN
    upvar 0 x y
    set y [gets stdin]
    set y [string map {a b} CLEAN]
    eval $x
}
p
