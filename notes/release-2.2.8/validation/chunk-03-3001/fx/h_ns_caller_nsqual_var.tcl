puts "FXMARK h_ns_caller_nsqual_var"
set ::n 0
namespace eval ns {variable n 0}
namespace eval ns {variable n 0; proc inc {} {variable n; incr n}}
namespace eval ns2 {proc q {f} {variable ::ns::n; set n 1; ns::inc; return $n}}
proc qq {f} {ns2::q $f}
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

