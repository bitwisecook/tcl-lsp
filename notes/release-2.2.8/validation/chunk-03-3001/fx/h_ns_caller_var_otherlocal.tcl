puts "FXMARK h_ns_caller_var_otherlocal"
set ::n 0
namespace eval ns {variable n 0}
namespace eval ns {variable n 0; variable m 0; proc inc {} {variable n; incr n}; proc q {f} {variable m; set n 1; inc; return $n}}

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

