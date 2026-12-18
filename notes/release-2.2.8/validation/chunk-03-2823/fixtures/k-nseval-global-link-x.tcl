proc MARKCMD args {puts MARK; return 1}
proc CLEANCMD {} {puts clean; return 1}
proc 7 {} {puts MARK; return 1}
namespace eval nq {}
set ::x CLEANCMD
namespace eval nq {
    global x
    set x [gets stdin]
    eval $::nq::x
}
