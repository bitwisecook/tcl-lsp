proc MARKCMD args {puts MARK; return 1}
proc CLEANCMD {} {puts clean; return 1}
proc 7 {} {puts MARK; return 1}
namespace eval nq {}
namespace eval nq {variable x CLEANCMD}
proc nq::p {} {
    variable x
    set ::x [gets stdin]
    eval $x
}
set ::x CLEANCMD
nq::p
