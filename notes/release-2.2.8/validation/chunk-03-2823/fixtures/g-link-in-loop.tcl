proc MARKCMD args {puts MARK; return 1}
proc CLEANCMD {} {puts clean; return 1}
proc 7 {} {puts MARK; return 1}
namespace eval nq {}
proc p {} {
    set x CLEANCMD
    foreach i {1 2} {
        upvar 0 x y
        set y [gets stdin]
    }
    eval $x
}
p
