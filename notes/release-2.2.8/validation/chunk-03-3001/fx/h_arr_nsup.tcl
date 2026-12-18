puts "FXMARK h_arr_nsup"
set ::n 0
namespace eval ns {variable n 0}
namespace eval ns {variable n; array set n {a 0}; proc w {} {variable n; set n(a) 7}}
proc q {f} {namespace upvar ns n n; set n(a) 1; ns::w; return $n(a)}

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

