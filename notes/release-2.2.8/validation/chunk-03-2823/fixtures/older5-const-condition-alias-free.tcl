proc p {} {
    set x {puts clean}
    set c 0
    if {$c} {set x [gets stdin]}
    eval $x
}
p
