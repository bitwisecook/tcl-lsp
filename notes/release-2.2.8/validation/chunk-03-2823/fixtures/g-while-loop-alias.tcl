proc MARKCMD args {puts MARK; return 1}
proc CLEANCMD {} {puts clean; return 1}
proc 7 {} {puts MARK; return 1}
namespace eval nq {}
proc p {} {
    set x CLEANCMD
    set i 0
    while {$i < 2} {
        upvar 0 x y
        set y [gets stdin]
        incr i
    }
    eval $x
}
p
