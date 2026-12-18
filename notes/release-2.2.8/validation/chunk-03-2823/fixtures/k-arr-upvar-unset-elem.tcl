proc MARKCMD args {puts MARK; return 1}
proc CLEANCMD {} {puts clean; return 1}
proc 7 {} {puts MARK; return 1}
namespace eval nq {}
proc p {} {
    set a(k) CLEANCMD
    upvar 0 a b
    set b(k) [gets stdin]
    unset b(k)
    set b(k) CLEANCMD
    eval $a(k)
}
p
