proc MARKCMD args {puts MARK; return 1}
proc CLEANCMD {} {puts clean; return 1}
proc 7 {} {puts MARK; return 1}
namespace eval nq {}
proc p {} {
    set x [dict create]
    set r [upvar 0 x y]
    dict set y k [gets stdin]
    eval [dict get $x k]
}
p
