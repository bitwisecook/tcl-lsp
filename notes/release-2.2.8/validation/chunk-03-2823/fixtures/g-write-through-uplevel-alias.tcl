proc MARKCMD args {puts MARK; return 1}
proc CLEANCMD {} {puts clean; return 1}
proc 7 {} {puts MARK; return 1}
namespace eval nq {}
proc p {} {
    set ::x CLEANCMD
    global x
    uplevel #0 {set x [gets stdin]}
    eval $x
}
p
