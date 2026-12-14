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
