proc MARKCMD args {puts MARK; return 1}
proc CLEANCMD {} {puts clean; return 1}
proc 7 {} {puts MARK; return 1}
namespace eval nq {}
namespace eval nq {variable v CLEANCMD; variable w CLEANCMD}
proc p {} {
    namespace upvar ::nq w a
    set a [gets stdin]
    eval $::nq::v
}
p
