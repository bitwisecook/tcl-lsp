proc MARKCMD args {puts MARK; return 1}
proc CLEANCMD {} {puts clean; return 1}
proc 7 {} {puts MARK; return 1}
namespace eval nq {}
proc p {} {
    set v CLEANCMD
    apply {{} {upvar 1 v w; set w [gets stdin]}}
    eval $v
}
p
