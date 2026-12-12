namespace eval ns {
    namespace eval tcl::mathfunc {
        proc poke {x} {uplevel 1 {set y 99}; return $x}
    }
    proc f {} {set y 1; set z [expr {poke(1)}]; return $y}
}
puts [ns::f]
