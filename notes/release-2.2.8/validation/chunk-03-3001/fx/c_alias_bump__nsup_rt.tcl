puts "FXMARK c_alias_bump__nsup_rt"
set ::n 0
namespace eval ns {variable n 0}
proc bump {nm} {upvar 1 $nm x; incr x}
interp alias {} ai {} bump n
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

