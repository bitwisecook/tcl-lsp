proc MARKCMD args {puts MARK; return 1}
proc CLEANCMD {} {puts clean; return 1}
proc 7 {} {puts MARK; return 1}
namespace eval nq {}
proc p {} {
    set x CLEANCMD
    interp alias {} ux {} upvar 0 x
    ux y
    set y [gets stdin]
    eval $x
}
p
