puts "FXMARK c_trans2__nsup_rt"
set ::n 0
namespace eval ns {variable n 0}
proc inner {} {upvar 2 n x; incr x}
proc ginc {} {inner}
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

