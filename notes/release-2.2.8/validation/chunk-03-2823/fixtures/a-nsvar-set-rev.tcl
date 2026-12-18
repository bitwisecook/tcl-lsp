proc MARKCMD args {puts MARK; return 1}
proc CLEANCMD {} {puts clean; return 1}
proc 7 {} {puts MARK; return 1}
namespace eval nq {}
namespace eval nsa {variable v}
proc nsa::p {} {
    set ::nsa::v CLEANCMD
    variable v
    set ::nsa::v [gets stdin]
    eval $v
}
nsa::p
