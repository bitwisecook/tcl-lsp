proc MARKCMD args {puts MARK; return 1}
proc CLEANCMD {} {puts clean; return 1}
proc 7 {} {puts MARK; return 1}
namespace eval nq {}
proc p {pair} {
    set x CLEANCMD
    upvar 0 x a
    upvar 0 {*}$pair
    set a [gets stdin]
    set x CLEANCMD
    eval $a
}
p {y a}
