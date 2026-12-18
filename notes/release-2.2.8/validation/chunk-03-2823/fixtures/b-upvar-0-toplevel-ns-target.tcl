proc MARKCMD args {puts MARK; return 1}
proc CLEANCMD {} {puts clean; return 1}
proc 7 {} {puts MARK; return 1}
namespace eval nq {}
set ::nq::x CLEANCMD
upvar 0 ::nq::x y
set y [gets stdin]
eval $nq::x
