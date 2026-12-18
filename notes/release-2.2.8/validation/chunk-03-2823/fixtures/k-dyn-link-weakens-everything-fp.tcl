proc MARKCMD args {puts MARK; return 1}
proc CLEANCMD {} {puts clean; return 1}
proc 7 {} {puts MARK; return 1}
namespace eval nq {}
proc p {} {
    set x CLEANCMD
    set z CLEANCMD
    upvar 0 z y
    upvar 0 $::env(FOO) w
    set y [gets stdin]
    eval $x
}
p
