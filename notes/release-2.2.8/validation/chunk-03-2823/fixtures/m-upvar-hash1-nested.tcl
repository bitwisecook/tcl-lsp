proc MARKCMD args {puts MARK; return 1}
proc CLEANCMD {} {puts clean; return 1}
proc 7 {} {puts MARK; return 1}
namespace eval nq {}
proc q {} {
    upvar #1 x y
    set y [gets stdin]
}
proc p {} {
    set x CLEANCMD
    q
    eval $x
}
p
