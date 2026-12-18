puts "FXMARK s_nsevalproc_nsvar"
set ::n 0
namespace eval ns {variable n 0}
namespace eval ns {proc inc {} {variable n; incr n}}
namespace eval ns {variable n; proc q {f} {variable n; set n 1; ns::inc; return $n}}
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

