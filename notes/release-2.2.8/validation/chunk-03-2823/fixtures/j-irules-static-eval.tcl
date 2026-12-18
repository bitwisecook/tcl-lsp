proc MARKCMD args {puts MARK; return 1}
proc CLEANCMD {} {puts clean; return 1}
proc 7 {} {puts MARK; return 1}
namespace eval nq {}
when HTTP_REQUEST {
    set static::x CLEANCMD
    set y [HTTP::uri]
    upvar 0 y z
    eval $z
}
