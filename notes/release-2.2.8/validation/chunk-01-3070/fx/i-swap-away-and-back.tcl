namespace eval n {proc foo {} {return F} ;# D ::n::foo ::n::bar
}
rename ::n::foo ::n::bar
namespace eval n {proc foo {} {return G} ;# D ::n::foo
}
puts "T1=[catch {::n::foo} v]|$v|[catch {namespace origin ::n::foo} o]|$o"
puts "T2=[catch {::n::bar} v]|$v|[catch {namespace origin ::n::bar} o]|$o"
