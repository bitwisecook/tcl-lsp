proc MARKCMD args {puts MARK; return 1}
proc CLEANCMD {} {puts clean; return 1}
proc 7 {} {puts MARK; return 1}
namespace eval nq {}
proc p {} {
    set k key
    set a($k) {}
    upvar 0 a b
    lappend b($k) [gets stdin]
    eval $a($k)
}
p
