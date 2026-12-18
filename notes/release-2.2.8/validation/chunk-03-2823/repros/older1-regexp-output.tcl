proc p {} {
    set x {puts clean}
    regexp {.+} [gets stdin] x
    eval $x
}
p
