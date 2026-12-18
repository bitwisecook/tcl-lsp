proc MARKCMD args {puts MARK; return 1}
proc CLEANCMD {} {puts clean; return 1}
proc 7 {} {puts MARK; return 1}
namespace eval nq {}
proc p {} {
    set ::a CLEANCMD
    set ::b CLEANCMD
    global a b
    set b [gets stdin]
    eval $a
}
p
