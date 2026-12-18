proc MARKCMD args {puts MARK; return 1}
proc CLEANCMD {} {puts clean; return 1}
proc 7 {} {puts MARK; return 1}
namespace eval nq {}
proc p {} {
    set a(k) [dict create k CLEANCMD]
    upvar 0 a(k) y
    dict set y k [gets stdin]
    eval [dict get $a(k) k]
}
p
