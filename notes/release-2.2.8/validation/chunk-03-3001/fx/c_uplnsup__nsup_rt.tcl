puts "FXMARK c_uplnsup__nsup_rt"
set ::n 0
namespace eval ns {variable n 0}
proc ginc {} {uplevel 1 {namespace upvar ns n n; incr n}}
proc q {f} {set l n; namespace upvar ns n $l; set n 1; ginc; return $n}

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

