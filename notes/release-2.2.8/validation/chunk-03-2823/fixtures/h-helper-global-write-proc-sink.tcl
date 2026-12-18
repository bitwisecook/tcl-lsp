proc MARKCMD args {puts MARK; return 1}
proc CLEANCMD {} {puts clean; return 1}
proc 7 {} {puts MARK; return 1}
namespace eval nq {}
set g CLEANCMD
proc h {} {
    set ::g [gets stdin]
}
proc p {} {
    global g
    h
    eval $g
}
p
