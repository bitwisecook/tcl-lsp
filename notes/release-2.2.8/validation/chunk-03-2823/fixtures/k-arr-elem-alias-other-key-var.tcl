proc MARKCMD args {puts MARK; return 1}
proc CLEANCMD {} {puts clean; return 1}
proc 7 {} {puts MARK; return 1}
namespace eval nq {}
proc p {} {
    set k j
    set a(k) CLEANCMD
    set a(j) CLEANCMD
    upvar 0 a($k) y
    set y [gets stdin]
    eval $a(k)
}
p
