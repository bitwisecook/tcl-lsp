proc MARKCMD args {puts MARK; return 1}
proc CLEANCMD {} {puts clean; return 1}
proc 7 {} {puts MARK; return 1}
namespace eval nq {}
proc h {} {
    set x CLEANCMD
    upvar 0 x y
    set y [gets stdin]
    return $x
}
set x [h]
eval $x
