proc CLEANCMD {} {puts clean}
proc MARKCMD {} {puts MARK}
set x CLEANCMD
proc p {} {
    global x
    set c 0
    if {$c} {set ::x [gets stdin]}
    eval $::x
}
p
