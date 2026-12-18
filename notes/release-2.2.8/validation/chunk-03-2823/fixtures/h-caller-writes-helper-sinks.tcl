proc MARKCMD args {puts MARK; return 1}
proc CLEANCMD {} {puts clean; return 1}
proc 7 {} {puts MARK; return 1}
namespace eval nq {}
proc h {} {
    upvar 1 v w
    eval $w
}
proc p {} {
    set v [gets stdin]
    h
}
p
