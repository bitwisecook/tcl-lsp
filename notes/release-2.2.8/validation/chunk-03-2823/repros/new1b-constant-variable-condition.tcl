proc p {} {
    set x {puts clean}
    upvar 0 x y
    set c 0
    if {$c} {set y [gets stdin]}
    eval $x
}
p
