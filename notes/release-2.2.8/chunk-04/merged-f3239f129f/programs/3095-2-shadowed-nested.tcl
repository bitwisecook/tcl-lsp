proc upvar args {return {}}
proc p {} {
    set x [list puts clean]
    set ignored [upvar 0 x a]
    set a [gets stdin]
    eval $x
}
p
