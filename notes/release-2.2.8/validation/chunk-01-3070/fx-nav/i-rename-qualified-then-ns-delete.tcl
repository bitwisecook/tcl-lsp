namespace eval n {proc foo {} {return F} ;# D ::n::foo ::m::bar
}
namespace eval m {}
rename ::n::foo ::m::bar
namespace delete n
puts [join [list T1 [catch {::m::bar} v] $v [catch {namespace origin ::m::bar} o] $o] |]
