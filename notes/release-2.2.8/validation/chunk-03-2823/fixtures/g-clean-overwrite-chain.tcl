proc MARKCMD args {puts MARK; return 1}
proc CLEANCMD {} {puts clean; return 1}
proc 7 {} {puts MARK; return 1}
namespace eval nq {}
proc p {} {
    set x CLEANCMD
    upvar 0 x a
    upvar 0 a b
    set b [gets stdin]
    set x CLEANCMD
    eval $b
}
p
