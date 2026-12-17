namespace eval n {proc foo {} {return F} ;# D ::n::foo ::m::bar
}
namespace eval m {}
rename ::n::foo ::m::bar
namespace delete m
puts [join [list T1 [catch {::m::bar} v] $v [catch {namespace origin ::m::bar} o] $o] |]
puts [join [list T2 [catch {::n::foo} v] $v [catch {namespace origin ::n::foo} o] $o] |]
