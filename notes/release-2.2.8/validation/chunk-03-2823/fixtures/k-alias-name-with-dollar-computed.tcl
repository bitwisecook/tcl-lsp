proc MARKCMD args {puts MARK; return 1}
proc CLEANCMD {} {puts clean; return 1}
proc 7 {} {puts MARK; return 1}
namespace eval nq {}
proc p {} {
    set x CLEANCMD
    set n x
    upvar 0 $n y
    set y CLEANCMD
    set q [gets stdin]
    eval $x
}
p
