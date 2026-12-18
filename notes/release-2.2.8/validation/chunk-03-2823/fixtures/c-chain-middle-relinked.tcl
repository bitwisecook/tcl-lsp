proc MARKCMD args {puts MARK; return 1}
proc CLEANCMD {} {puts clean; return 1}
proc 7 {} {puts MARK; return 1}
namespace eval nq {}
proc p {} {
    set x0 CLEANCMD
    set z CLEANCMD
    upvar 0 x0 x1
    upvar 0 x1 x2
    upvar 0 z x2
    set x2 [gets stdin]
    eval $x0
}
p
