proc MARKCMD args {puts MARK; return 1}
proc CLEANCMD {} {puts clean; return 1}
proc 7 {} {puts MARK; return 1}
namespace eval nq {}
proc p {} {
    set ::g2 CLEANCMD
    global g1 g2 g3
    set ::g2 [gets stdin]
    eval $g2
}
p
