proc MARKCMD args {puts MARK; return 1}
proc CLEANCMD {} {puts clean; return 1}
proc 7 {} {puts MARK; return 1}
namespace eval nq {}
proc p {} {
    set ::g CLEANCMD
    global g
    upvar 0 g h
    upvar 0 h i
    set ::g [gets stdin]
    eval $i
}
p
