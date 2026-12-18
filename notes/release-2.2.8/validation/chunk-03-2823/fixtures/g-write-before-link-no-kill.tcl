proc MARKCMD args {puts MARK; return 1}
proc CLEANCMD {} {puts clean; return 1}
proc 7 {} {puts MARK; return 1}
namespace eval nq {}
proc p {} {
    set x [gets stdin]
    set a CLEANCMD
    unset a
    upvar 0 x a
    eval $x
}
p
