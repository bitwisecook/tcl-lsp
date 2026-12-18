proc MARKCMD args {puts MARK; return 1}
proc CLEANCMD {} {puts clean; return 1}
proc 7 {} {puts MARK; return 1}
namespace eval nq {}
namespace eval n1 {namespace eval n2 {variable v CLEANCMD}}
namespace eval n2 {variable v CLEANCMD}
proc n1::p {} {
    variable n2::v
    set v [gets stdin]
    eval $::n2::v
}
n1::p
