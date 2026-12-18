proc MARKCMD args {puts MARK; return 1}
proc CLEANCMD {} {puts clean; return 1}
proc 7 {} {puts MARK; return 1}
namespace eval nq {}
proc p {} {
    set ::g [dict create]
    global g
    dict set g k [gets stdin]
    eval [dict get $::g k]
}
p
