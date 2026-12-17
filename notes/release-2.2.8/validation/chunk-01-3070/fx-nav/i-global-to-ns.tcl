proc foo {} {return F} ;# D ::foo ::n::foo
namespace eval n {}
rename ::foo ::n::foo
puts [join [list T1 [catch {foo} v] $v [catch {namespace origin foo} o] $o] |]
puts [join [list T2 [catch {::n::foo} v] $v [catch {namespace origin ::n::foo} o] $o] |]
namespace eval n {puts [join [list T3 [catch {foo} v] $v [catch {namespace origin foo} o] $o] |]}
