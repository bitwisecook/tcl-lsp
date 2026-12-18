proc p {} {
    set a(k) {puts clean}
    upvar 0 a b
    set b(k) [gets stdin]
    eval $a(k)
}
p
