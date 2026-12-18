proc MARKCMD args {puts MARK; return 1}
proc CLEANCMD {} {puts clean; return 1}
proc 7 {} {puts MARK; return 1}
namespace eval nq {}
proc p {target} {
    set x CLEANCMD
    upvar 0 x a
    upvar 0 $target a
    set a [gets stdin]
    set x CLEANCMD
    eval $a
}
p y
