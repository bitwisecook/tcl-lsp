puts "FXMARK s_nsevalproc_bump"
set ::n 0
namespace eval ns {variable n 0}
proc bump {nm} {upvar 1 $nm x; incr x}
namespace eval ns {variable n; proc q {f} {variable n; set n 1; bump n; return $n}}
proc qq {f} {ns::q $f}
proc q {f} {qq $f}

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

