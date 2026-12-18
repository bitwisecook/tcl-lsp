proc run {c} {eval $c}
proc p {} {
    set x {puts clean}
    upvar 0 x y
    set y [gets stdin]
    run $x
}
p
