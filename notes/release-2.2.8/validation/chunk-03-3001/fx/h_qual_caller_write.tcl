puts "FXMARK h_qual_caller_write"
set ::n 0
namespace eval ns {variable n 0}
proc inc {} {incr ::n}
proc q {f} {set ::n 1; inc; return $::n}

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

