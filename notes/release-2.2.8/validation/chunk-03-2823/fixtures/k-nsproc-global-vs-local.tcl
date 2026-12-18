proc MARKCMD args {puts MARK; return 1}
proc CLEANCMD {} {puts clean; return 1}
proc 7 {} {puts MARK; return 1}
namespace eval nq {}
namespace eval nq {}
proc nq::p {} {
    set x CLEANCMD
    set ::x [gets stdin]
    eval $x
}
nq::p
