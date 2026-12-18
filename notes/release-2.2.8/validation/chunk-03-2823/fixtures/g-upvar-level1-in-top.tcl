proc MARKCMD args {puts MARK; return 1}
proc CLEANCMD {} {puts clean; return 1}
proc 7 {} {puts MARK; return 1}
namespace eval nq {}
set x CLEANCMD
proc p {} {
    upvar 1 x y
    set y [gets stdin]
}
p
eval $x
