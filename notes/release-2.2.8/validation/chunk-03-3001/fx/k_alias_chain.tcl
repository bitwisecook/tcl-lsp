puts "FXMARK k_alias_chain"
set ::n 0
namespace eval ns {variable n 0}
proc linkg {} {uplevel 1 {global n}}
interp alias {} la {} linkg
interp alias {} lb {} la
proc ginc {} {global n; incr n}
proc q {f} {lb; set n 1; ginc; return $n}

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

