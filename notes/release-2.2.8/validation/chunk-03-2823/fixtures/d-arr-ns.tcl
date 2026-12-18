proc MARKCMD args {puts MARK; return 1}
proc CLEANCMD {} {puts clean; return 1}
proc 7 {} {puts MARK; return 1}
namespace eval nq {}
namespace eval nq {variable a; set a(k) CLEANCMD}
set ::nq::a(k) [gets stdin]
eval $nq::a(k)
