proc MARKCMD args {puts MARK; return 1}
proc CLEANCMD {} {puts clean; return 1}
proc 7 {} {puts MARK; return 1}
namespace eval nq {}
proc p {n} {
    set x CLEANCMD
    upvar 0 x y
    if {$n > 0} {p [expr {$n - 1}]}
    eval $y
    set y [gets stdin]
}
p 1
