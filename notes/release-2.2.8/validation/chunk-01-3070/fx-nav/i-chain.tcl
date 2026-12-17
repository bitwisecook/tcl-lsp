namespace eval n {proc foo {} {return F} ;# D ::n::foo ::n::bar ::n::baz
}
rename ::n::foo ::n::bar
rename ::n::bar ::n::baz
puts [join [list T1 [catch {::n::baz} v] $v [catch {namespace origin ::n::baz} o] $o] |]
puts [join [list T2 [catch {::n::bar} v] $v [catch {namespace origin ::n::bar} o] $o] |]
puts [join [list T3 [catch {::n::foo} v] $v [catch {namespace origin ::n::foo} o] $o] |]
