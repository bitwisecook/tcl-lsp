proc CLEANCMD {} {puts clean}
proc MARKCMD {} {puts MARK}
proc p {} {
    set x CLEANCMD
    upvar 0 x y
    if {1 || [set y [gets stdin]]} {}
    eval $x
}
p
