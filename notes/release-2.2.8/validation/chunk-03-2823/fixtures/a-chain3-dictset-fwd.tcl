proc MARKCMD args {puts MARK; return 1}
proc CLEANCMD {} {puts clean; return 1}
proc 7 {} {puts MARK; return 1}
namespace eval nq {}
proc p {} {
    set x0 [dict create]
    upvar 0 x0 x1
    upvar 0 x1 x2
    upvar 0 x2 x3
    dict set x3 k [gets stdin]
    eval [dict get $x0 k]
}
p
