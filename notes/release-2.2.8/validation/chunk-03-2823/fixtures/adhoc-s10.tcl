proc CLEANCMD {} {puts clean}
proc MARKCMD {} {puts MARK}
proc p {} {
    set x CLEANCMD
    upvar 0 x y
    set n 3
    if {$n > 5} {set y [gets stdin]}
    eval $x
}
p
