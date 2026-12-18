proc MARKCMD args {puts MARK; return 1}
proc CLEANCMD {} {puts clean; return 1}
proc 7 {} {puts MARK; return 1}
namespace eval nq {}
proc p {} {
    set ::g2 [dict create]
    global g1 g2 g3
    dict set ::g2 k [gets stdin]
    eval [dict get $g2 k]
}
p
