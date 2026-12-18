proc MARKCMD args {puts MARK; return 1}
proc CLEANCMD {} {puts clean; return 1}
proc 7 {} {puts MARK; return 1}
namespace eval nq {}
proc p {} {
    set x [gets stdin]
    upvar 0 x y
    eval {upvar 0 z y}
    set y CLEANCMD
    eval $x
}
p
