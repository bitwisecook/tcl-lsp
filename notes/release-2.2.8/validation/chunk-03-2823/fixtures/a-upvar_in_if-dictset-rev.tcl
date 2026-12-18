proc MARKCMD args {puts MARK; return 1}
proc CLEANCMD {} {puts clean; return 1}
proc 7 {} {puts MARK; return 1}
namespace eval nq {}
proc p {} {
    set x [dict create]
    if {1} {
        upvar 0 x y
    }
    dict set x k [gets stdin]
    eval [dict get $y k]
}
p
