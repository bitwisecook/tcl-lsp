proc MARKCMD args {puts MARK; return 1}
proc CLEANCMD {} {puts clean; return 1}
proc 7 {} {puts MARK; return 1}
namespace eval nq {}
namespace eval sub {variable v CLEANCMD}
namespace eval nq {
    namespace eval sub {variable v CLEANCMD}
    namespace upvar sub v a
    set a [gets stdin]
    eval $::sub::v
}
