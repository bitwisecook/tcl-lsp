proc CLEANCMD {} {puts clean}
proc MARKCMD {} {puts MARK}
proc p {} {
    set x CLEANCMD
    upvar 0 x y
    if {[info exists nosuch]} {set y [gets stdin]}
    eval $x
}
p
