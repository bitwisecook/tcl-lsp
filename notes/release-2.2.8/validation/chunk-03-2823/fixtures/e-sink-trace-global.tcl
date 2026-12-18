proc MARKCMD args {puts MARK; return 1}
proc CLEANCMD {} {puts clean; return 1}
proc 7 {} {puts MARK; return 1}
namespace eval nq {}
proc p {} {
    set ::g CLEANCMD
    global g
    set g [gets stdin]
    trace add variable zz write $::g; set zz 1
}
p
