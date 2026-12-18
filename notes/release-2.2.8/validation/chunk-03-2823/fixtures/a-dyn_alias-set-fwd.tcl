proc MARKCMD args {puts MARK; return 1}
proc CLEANCMD {} {puts clean; return 1}
proc 7 {} {puts MARK; return 1}
namespace eval nq {}
proc p {} {
    set x CLEANCMD
    set n y
    upvar 0 x $n
    set y [gets stdin]
    eval $x
}
p
