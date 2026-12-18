proc MARKCMD args {puts MARK; return 1}
proc CLEANCMD {} {puts clean; return 1}
proc 7 {} {puts MARK; return 1}
namespace eval nq {}
proc p {} {
    set x0 CLEANCMD
    upvar 0 x0 x1
    upvar 0 x1 x2
    upvar 0 x2 x3
    upvar 0 x3 x4
    upvar 0 x4 x5
    upvar 0 x5 x6
    upvar 0 x6 x7
    upvar 0 x7 x8
    upvar 0 x8 x9
    upvar 0 x9 x10
    upvar 0 x10 x11
    upvar 0 x11 x12
    set x12 [gets stdin]
    eval $x0
}
p
