proc MARKCMD args {puts MARK; return 1}
proc CLEANCMD {} {puts clean; return 1}
proc 7 {} {puts MARK; return 1}
namespace eval nq {}
namespace eval inner {variable v CLEANCMD}
namespace eval nq {
    namespace eval inner {variable v CLEANCMD}
    set inner::v [gets stdin]
    eval $::inner::v
}
