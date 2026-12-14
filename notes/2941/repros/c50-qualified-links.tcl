namespace eval ::ns {}
proc global_link {v} {global ::ns::c; set c(::seen) $v; return $c(::seen)}
proc namespace_link {v} {variable ::ns::d; set d(::seen) $v; return $d(::seen)}
proc dynamic_link {v suffix} {global ::ns::e$suffix; set e1(::seen) $v; return $e1(::seen)}
proc quoted_link {v} {global "::ns::f"; set f(::seen) $v; return $f(::seen)}
proc quoted_declaration {} {global "::ns::c"; return ok}
proc escaped_declaration {} {variable ::ns::\x64; return ok}
puts [list [global_link 5] [namespace_link 6] [dynamic_link 7 1] [quoted_link 8]]
puts [list $::ns::c(::seen) $::ns::d(::seen) $::ns::e1(::seen) $::ns::f(::seen)]
puts [list [quoted_declaration] [escaped_declaration]]
proc empty_declaration {} {global ::; return ok}
proc empty_link {v} {global ::; set {} $v; return [set {}]}
puts [list [empty_declaration] [empty_link 9] [set {}]]
proc expanded_declaration {} {global {*}{::ns::c}; return ok}
proc expanded_link {v} {global {*}{::ns::g}; set g(::seen) $v; return $g(::seen)}
proc dynamic_expansion {names} {global {*}$names; return ok}
if {[package vcompare [info tclversion] 8.5] >= 0} {
    puts [list [expanded_declaration] [expanded_link 10] $::ns::g(::seen) [dynamic_expansion {::ns::c}]]
}
