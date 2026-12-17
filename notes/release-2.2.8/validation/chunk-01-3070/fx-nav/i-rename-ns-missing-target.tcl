namespace eval n {proc foo {} {return F} ;# D ::n::foo
}
catch {rename ::n::foo ::nosuchns::bar}
puts [join [list T1 [catch {::n::foo} v] $v [catch {namespace origin ::n::foo} o] $o] |]
puts [join [list T2 [catch {::nosuchns::bar} v] $v [catch {namespace origin ::nosuchns::bar} o] $o] |]
