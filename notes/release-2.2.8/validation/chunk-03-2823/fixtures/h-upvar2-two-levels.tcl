proc MARKCMD args {puts MARK; return 1}
proc CLEANCMD {} {puts clean; return 1}
proc 7 {} {puts MARK; return 1}
namespace eval nq {}
proc h2 {} {
    upvar 2 v w
    set w [gets stdin]
}
proc h1 {} {
    h2
}
proc p {} {
    set v CLEANCMD
    h1
    eval $v
}
p
