proc MARKCMD args {puts MARK; return 1}
proc CLEANCMD {} {puts clean; return 1}
proc 7 {} {puts MARK; return 1}
namespace eval nq {}
namespace eval nq {variable v CLEANCMD}
proc nq::h {} {
    variable v
    eval $v
}
set ::nq::v [gets stdin]
nq::h
