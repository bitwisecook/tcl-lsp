proc MARKCMD args {puts MARK; return 1}
proc CLEANCMD {} {puts clean; return 1}
proc 7 {} {puts MARK; return 1}
namespace eval nq {}
proc h2 {} {
    upvar 1 w z
    set z [gets stdin]
}
proc h1 {} {
    upvar 1 v w
    h2
}
proc p {} {
    set v CLEANCMD
    h1
    eval $v
}
p
