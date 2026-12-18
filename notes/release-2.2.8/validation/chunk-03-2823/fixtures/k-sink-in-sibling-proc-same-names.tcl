proc MARKCMD args {puts MARK; return 1}
proc CLEANCMD {} {puts clean; return 1}
proc 7 {} {puts MARK; return 1}
namespace eval nq {}
proc q {} {
    set x CLEANCMD
    upvar 0 x y
    set y [gets stdin]
    return $x
}
proc p {} {
    set x CLEANCMD
    upvar 0 x y
    eval $y
}
q
p
