proc p {} {
    set a(k) {puts clean}
    upvar 0 a(k) y
    set y [gets stdin]
    eval $a(k)
}
p
