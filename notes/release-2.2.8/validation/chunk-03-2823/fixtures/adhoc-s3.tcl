proc CLEANCMD {} {puts clean}
proc MARKCMD {} {puts MARK}
proc p {} {
    set x CLEANCMD
    upvar 0 x y
    set c 0
    if {$c} {set y [gets stdin]}
    eval $x
}
p
