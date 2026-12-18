proc CLEANCMD {} {puts clean}
proc MARKCMD {} {puts MARK}
proc p {} {
    set x CLEANCMD
    set n 3
    if {$n > 5} {set x [gets stdin]}
    eval $x
}
p
