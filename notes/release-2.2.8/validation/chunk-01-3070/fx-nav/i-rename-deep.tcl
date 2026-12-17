namespace eval a::b {proc foo {} {return F} ;# D ::a::b::foo ::a::c::foo
}
namespace eval a::c {}
rename ::a::b::foo ::a::c::foo
puts [join [list T1 [catch {::a::c::foo} v] $v [catch {namespace origin ::a::c::foo} o] $o] |]
puts [join [list T2 [catch {::a::b::foo} v] $v [catch {namespace origin ::a::b::foo} o] $o] |]
namespace eval a::c {puts [join [list T3 [catch {foo} v] $v [catch {namespace origin foo} o] $o] |]}
