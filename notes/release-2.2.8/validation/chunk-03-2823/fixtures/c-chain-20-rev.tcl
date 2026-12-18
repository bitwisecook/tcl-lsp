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
    upvar 0 x12 x13
    upvar 0 x13 x14
    upvar 0 x14 x15
    upvar 0 x15 x16
    upvar 0 x16 x17
    upvar 0 x17 x18
    upvar 0 x18 x19
    upvar 0 x19 x20
    set x0 [gets stdin]
    eval $x20
}
p
