puts "FXMARK c_trans_ns__var"
set ::n 0
namespace eval ns {variable n 0}
namespace eval ns {proc inc {} {variable n; incr n}}
proc ginc {} {ns::inc}
namespace eval ns {proc q {f} {variable n; set n 1; ginc; return $n}}

proc dump {} {
    set o {}
    foreach v {::n ::ns::n} {
        if {[info exists $v]} {lappend o "$v=[set $v]"} else {lappend o "$v=-"}
    }
    return $o
}
foreach f {0 1} {
    set rc [catch {ns::q $f} r]
    puts "f=$f rc=$rc r=<$r> [dump]"
}

