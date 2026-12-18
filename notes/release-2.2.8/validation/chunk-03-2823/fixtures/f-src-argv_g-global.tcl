proc MARKCMD args {puts MARK; return 1}
proc CLEANCMD {} {puts clean; return 1}
proc 7 {} {puts MARK; return 1}
namespace eval nq {}
proc p {} {
    global argv
    set ::g CLEANCMD
    global g
    set g [lindex $argv 0]
    eval $::g
}
p
