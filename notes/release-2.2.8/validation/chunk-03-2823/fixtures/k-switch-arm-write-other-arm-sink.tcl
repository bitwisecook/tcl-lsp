proc MARKCMD args {puts MARK; return 1}
proc CLEANCMD {} {puts clean; return 1}
proc 7 {} {puts MARK; return 1}
namespace eval nq {}
proc p {} {
    set x CLEANCMD
    upvar 0 x y
    switch $::env(BR) {
        0 {set y [gets stdin]}
        default {eval $x }
    }
}
p
