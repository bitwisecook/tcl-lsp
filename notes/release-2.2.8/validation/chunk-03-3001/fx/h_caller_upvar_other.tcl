puts "FXMARK h_caller_upvar_other"
set ::n 0
namespace eval ns {variable n 0}
proc ginc {} {global n; incr n}
proc q {f} {upvar #0 n m; set n 1; ginc; return "$n $m"}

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

