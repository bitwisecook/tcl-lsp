proc CLEANCMD {} {puts clean}
proc MARKCMD {} {puts MARK}
proc p {} {
    set x CLEANCMD
    set c 0
    if {$c} {set x [gets stdin]}
    upvar 0 x z
    eval $z
}
p
