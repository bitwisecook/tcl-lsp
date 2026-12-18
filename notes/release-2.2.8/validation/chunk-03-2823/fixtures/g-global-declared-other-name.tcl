proc MARKCMD args {puts MARK; return 1}
proc CLEANCMD {} {puts clean; return 1}
proc 7 {} {puts MARK; return 1}
namespace eval nq {}
proc p {} {
    set ::g CLEANCMD
    set ::h CLEANCMD
    global h
    set h [gets stdin]
    eval $::g
}
p
