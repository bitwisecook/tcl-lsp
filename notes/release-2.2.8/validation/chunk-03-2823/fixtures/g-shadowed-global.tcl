proc MARKCMD args {puts MARK; return 1}
proc CLEANCMD {} {puts clean; return 1}
proc 7 {} {puts MARK; return 1}
namespace eval nq {}
proc global args {}
proc p {} {
    set ::g [gets stdin]
    global g
    set g CLEANCMD
    eval $::g
}
p
