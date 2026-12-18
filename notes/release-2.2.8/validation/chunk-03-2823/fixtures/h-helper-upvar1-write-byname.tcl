proc MARKCMD args {puts MARK; return 1}
proc CLEANCMD {} {puts clean; return 1}
proc 7 {} {puts MARK; return 1}
namespace eval nq {}
proc h {n} {
    upvar 1 $n w
    set w [gets stdin]
}
proc p {} {
    set v CLEANCMD
    h v
    eval $v
}
p
