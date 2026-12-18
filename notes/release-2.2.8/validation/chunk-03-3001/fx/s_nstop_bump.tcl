puts "FXMARK s_nstop_bump"
set ::n 0
namespace eval ns {variable n 0}
proc bump {nm} {upvar 1 $nm x; incr x}
proc q {f} {}
namespace eval ns {set n 1; bump n; puts "nstop n=$n"}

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

