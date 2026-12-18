proc MARKCMD args {puts MARK; return 1}
proc CLEANCMD {} {puts clean; return 1}
proc 7 {} {puts MARK; return 1}
namespace eval nq {}
proc p {} {
    set s [socket localhost 9]
    set ::g CLEANCMD
    global g
    set g [read $s]
    eval $::g
}
