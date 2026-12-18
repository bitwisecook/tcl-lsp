puts "FXMARK c_oo_var__rt_lnkv"
set ::n 0
namespace eval ns {variable n 0}
oo::class create C {variable n; constructor {} {set n 0}; method inc {} {incr n}}
C create o
set ::lnk {variable n}
namespace eval ns {proc q {f} {eval $::lnk; set n 1; o inc; return $n}}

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

