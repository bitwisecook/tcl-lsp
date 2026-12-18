proc MARKCMD args {puts MARK; return 1}
proc CLEANCMD {} {puts clean; return 1}
proc 7 {} {puts MARK; return 1}
namespace eval nq {}
proc p {} {
    set x CLEANCMD
    set z CLEANCMD
    foreach v {x z} {
        upvar 0 $v y
    }
    set y [gets stdin]
    eval $x
}
p
