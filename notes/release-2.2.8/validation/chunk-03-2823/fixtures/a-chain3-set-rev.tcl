proc MARKCMD args {puts MARK; return 1}
proc CLEANCMD {} {puts clean; return 1}
proc 7 {} {puts MARK; return 1}
namespace eval nq {}
proc p {} {
    set x0 CLEANCMD
    upvar 0 x0 x1
    upvar 0 x1 x2
    upvar 0 x2 x3
    set x0 [gets stdin]
    eval $x3
}
p
