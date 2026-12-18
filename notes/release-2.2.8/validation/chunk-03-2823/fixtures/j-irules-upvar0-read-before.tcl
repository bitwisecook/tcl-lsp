proc MARKCMD args {puts MARK; return 1}
proc CLEANCMD {} {puts clean; return 1}
proc 7 {} {puts MARK; return 1}
namespace eval nq {}
when HTTP_REQUEST {
    set x CLEANCMD
    upvar 0 x y
    eval $x
    set y [HTTP::uri]
}
