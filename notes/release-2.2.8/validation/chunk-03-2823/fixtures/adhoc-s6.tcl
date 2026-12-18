proc CLEANCMD {} {puts clean}
proc MARKCMD {} {puts MARK}
proc p {} {
    set x CLEANCMD
    upvar 0 x y
    for {set i 0} {$i < 0} {incr i} {set y [gets stdin]}
    eval $x
}
p
