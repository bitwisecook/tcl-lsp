proc MARKCMD args {puts MARK; return 1}
proc CLEANCMD {} {puts clean; return 1}
proc 7 {} {puts MARK; return 1}
namespace eval nq {}
proc p {} {
    set v CLEANCMD
    set z [gets stdin]
    upvar 0 z q
    uplevel 0 {eval $v}
}
p
