proc MARKCMD args {puts MARK; return 1}
proc CLEANCMD {} {puts clean; return 1}
proc 7 {} {puts MARK; return 1}
namespace eval nq {}
proc p {} {
    set a(k) {}
    set c(k) {}
    upvar 0 c b
    lappend b(k) [gets stdin]
    eval $a(k)
}
p
