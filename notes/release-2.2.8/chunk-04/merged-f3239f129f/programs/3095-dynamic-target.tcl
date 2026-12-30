proc p {t} {
    set x [gets stdin]
    upvar 0 $t a
    eval $a
}
p x
