namespace eval n {proc foo {} {return F} ;# D ::n::foo ::m::foo
}
namespace eval m {}
rename ::n::foo ::m::foo
puts [join [list T1 [catch {::m::foo} v] $v [catch {namespace origin ::m::foo} o] $o] |]
puts [join [list T2 [catch {::n::foo} v] $v [catch {namespace origin ::n::foo} o] $o] |]
namespace eval m {puts [join [list T3 [catch {foo} v] $v [catch {namespace origin foo} o] $o] |]}
namespace eval n {puts [join [list T4 [catch {foo} v] $v [catch {namespace origin foo} o] $o] |]}
