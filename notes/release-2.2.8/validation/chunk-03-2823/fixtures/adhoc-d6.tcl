proc CLEANCMD {} {puts clean}
proc MARKCMD {} {puts MARK}
proc p {} {
    set x CLEANCMD
    for {set i 0} {$i < 0} {incr i} {set x [gets stdin]}
    eval $x
}
p
