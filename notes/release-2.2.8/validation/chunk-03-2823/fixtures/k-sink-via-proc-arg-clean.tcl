proc MARKCMD args {puts MARK; return 1}
proc CLEANCMD {} {puts clean; return 1}
proc 7 {} {puts MARK; return 1}
namespace eval nq {}
proc q {c} {eval $c }
proc p {} {
    set x CLEANCMD
    set z CLEANCMD
    upvar 0 z y
    set y [gets stdin]
    q $x
}
p
