proc MARKCMD args {puts MARK; return 1}
proc CLEANCMD {} {puts clean; return 1}
proc 7 {} {puts MARK; return 1}
namespace eval nq {}
proc p {} {
    set a(k) CLEANCMD
    set c(k) CLEANCMD
    upvar 0 c b
    gets stdin b(k)
    eval $a(k)
}
p
