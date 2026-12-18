puts "FXMARK c_alias_late__rt_lnkv"
set ::n 0
namespace eval ns {variable n 0}
proc ginc {} {upvar 1 n x; incr x}
set ::lnk {variable n}
namespace eval ns {proc q {f} {eval $::lnk; set n 1; ai; return $n}}
interp alias {} ai {} ginc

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

