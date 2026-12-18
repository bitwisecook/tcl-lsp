proc MARKCMD args {puts MARK; return 1}
proc CLEANCMD {} {puts clean; return 1}
proc 7 {} {puts MARK; return 1}
namespace eval nq {}
when HTTP_REQUEST {
    set x ok
    upvar 0 x y
    set y [HTTP::header Host]
    HTTP::respond 200 content $x
}
