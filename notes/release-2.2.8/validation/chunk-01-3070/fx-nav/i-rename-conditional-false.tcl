namespace eval n {proc foo {} {return F} ;# D ::n::foo
}
if {0} {rename ::n::foo ::n::bar}
puts [join [list T1 [catch {::n::bar} v] $v [catch {namespace origin ::n::bar} o] $o] |]
puts [join [list T2 [catch {::n::foo} v] $v [catch {namespace origin ::n::foo} o] $o] |]
