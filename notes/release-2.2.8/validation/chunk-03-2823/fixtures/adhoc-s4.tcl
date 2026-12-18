proc CLEANCMD {} {puts clean}
proc MARKCMD {} {puts MARK}
proc p {} {
    set x CLEANCMD
    upvar 0 x y
    switch 1 {1 {set y CLEANCMD} default {set y [gets stdin]}}
    eval $x
}
p
