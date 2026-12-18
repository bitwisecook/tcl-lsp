proc MARKCMD args {puts MARK; return 1}
proc CLEANCMD {} {puts clean; return 1}
proc 7 {} {puts MARK; return 1}
namespace eval nq {}
set ::nq::v CLEANCMD
namespace eval nq {variable v}
set ::nq::v [gets stdin]
eval $nq::v
