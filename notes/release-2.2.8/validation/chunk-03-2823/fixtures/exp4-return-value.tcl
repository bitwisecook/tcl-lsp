proc h {} {
    set x {puts clean}
    upvar 0 x y
    set y [gets stdin]
    return $x
}
set r [h]
eval $r
