puts "FXMARK c_alias_nsv__nsup_rt"
set ::n 0
namespace eval ns {variable n 0}
namespace eval ns {proc inc {} {variable n; incr n}}
interp alias {} ai {} ns::inc
proc q {f} {set l n; namespace upvar ns n $l; set n 1; ai; return $n}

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

