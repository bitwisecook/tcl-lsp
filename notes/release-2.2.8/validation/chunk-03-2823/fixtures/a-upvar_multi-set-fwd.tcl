proc MARKCMD args {puts MARK; return 1}
proc CLEANCMD {} {puts clean; return 1}
proc 7 {} {puts MARK; return 1}
namespace eval nq {}
proc p {} {
    set y CLEANCMD
    upvar 0 x a y b
    set b [gets stdin]
    eval $y
}
p
