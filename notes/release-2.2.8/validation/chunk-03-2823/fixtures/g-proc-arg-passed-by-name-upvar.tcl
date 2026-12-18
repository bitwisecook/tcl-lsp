proc MARKCMD args {puts MARK; return 1}
proc CLEANCMD {} {puts clean; return 1}
proc 7 {} {puts MARK; return 1}
namespace eval nq {}
proc w {name} {
    upvar 1 $name v
    set v [gets stdin]
}
proc p {} {
    set x CLEANCMD
    w x
    eval $x
}
p
