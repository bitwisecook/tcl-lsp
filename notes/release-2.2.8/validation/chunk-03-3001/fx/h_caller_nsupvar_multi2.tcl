puts "FXMARK h_caller_nsupvar_multi2"
set ::n 0
namespace eval ns {variable n 0}
namespace eval ns {variable n 0; variable z 0; proc inc {} {variable n; incr n}}
proc q {f} {namespace upvar ns z m n n; set n 1; ns::inc; return $n}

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

