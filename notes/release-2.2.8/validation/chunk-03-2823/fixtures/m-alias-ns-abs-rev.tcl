proc MARKCMD args {puts MARK; return 1}
proc CLEANCMD {} {puts clean; return 1}
proc 7 {} {puts MARK; return 1}
namespace eval nq {}
namespace eval nq {variable v CLEANCMD}
proc p {} {
    upvar 0 ::nq::v y
    set ::nq::v [gets stdin]
    eval $y
}
p
