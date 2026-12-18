proc CLEANCMD {} {puts clean}
proc MARKCMD {} {puts MARK}
proc p {} {
    set x CLEANCMD
    if {0} {set x [gets stdin]}
    eval $x
}
p
