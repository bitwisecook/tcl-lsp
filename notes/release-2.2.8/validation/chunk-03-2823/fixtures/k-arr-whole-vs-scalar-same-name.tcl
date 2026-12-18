proc MARKCMD args {puts MARK; return 1}
proc CLEANCMD {} {puts clean; return 1}
proc 7 {} {puts MARK; return 1}
namespace eval nq {}
proc p {} {
    set a CLEANCMD
    set b(a) CLEANCMD
    upvar 0 b c
    set c(a) [gets stdin]
    eval $a
}
p
