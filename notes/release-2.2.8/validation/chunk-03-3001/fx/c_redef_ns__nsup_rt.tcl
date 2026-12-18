puts "FXMARK c_redef_ns__nsup_rt"
set ::n 0
namespace eval ns {variable n 0}
namespace eval ns {proc inc {} {variable n; incr n}}
proc q {f} {set l n; namespace upvar ns n $l; set n 1; ns::inc; return $n}
namespace eval ns {proc inc {} {upvar 1 n x; incr x}}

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

