proc MARKCMD args {puts MARK; return 1}
proc CLEANCMD {} {puts clean; return 1}
proc 7 {} {puts MARK; return 1}
namespace eval nq {}
proc p {} {
    global env
    set x CLEANCMD
    set x $env(FOO)
    eval $x
}
p
