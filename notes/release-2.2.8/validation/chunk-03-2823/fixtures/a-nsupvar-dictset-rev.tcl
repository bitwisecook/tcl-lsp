proc MARKCMD args {puts MARK; return 1}
proc CLEANCMD {} {puts clean; return 1}
proc 7 {} {puts MARK; return 1}
namespace eval nq {}
namespace eval nsb {variable v}
proc p {} {
    set ::nsb::v [dict create]
    namespace upvar ::nsb v a
    dict set ::nsb::v k [gets stdin]
    eval [dict get $a k]
}
p
