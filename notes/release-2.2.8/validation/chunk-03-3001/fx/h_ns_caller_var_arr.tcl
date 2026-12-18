puts "FXMARK h_ns_caller_var_arr"
set ::n 0
namespace eval ns {variable n 0}
namespace eval ns {variable n; array set n {}; proc inc {} {variable n; set n(a) 1}; proc q {f} {variable n; set n(a) 0; inc; return $n(a)}}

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

