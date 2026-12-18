puts "FXMARK k_oo_nsupvar"
set ::n 0
namespace eval ns {variable n 0}
oo::class create C {method l {} {uplevel 1 {namespace upvar ns n n}}}
C create o
namespace eval ns {proc inc {} {variable n; incr n}}
proc q {f} {o l; set n 1; ns::inc; return $n}

proc dump {} {
    set o {}
    foreach v {::n ::ns::n} {
        if {[info exists $v]} {lappend o "$v=[set $v]"} else {lappend o "$v=-"}
    }
    return $o
}
foreach f {0 1} {
    set rc [catch {q $f} r]
    puts "f=$f rc=$rc r=<$r> [dump]"
}

