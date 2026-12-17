namespace eval n {proc foo {} {return F} ;# D ::n::foo
 proc bar {} {return B} ;# D ::n::bar
}
catch {rename ::n::foo ::n::bar}
puts "T1=[catch {::n::bar} v]|$v|[catch {namespace origin ::n::bar} o]|$o"
puts "T2=[catch {::n::foo} v]|$v|[catch {namespace origin ::n::foo} o]|$o"
