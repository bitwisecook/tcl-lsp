namespace eval n {proc foo {} {return F} ;# D ::n::foo ::n::bar
}
rename ::n::foo ::n::bar
puts "T1=[catch {::n::bar} v]|$v|[catch {namespace origin ::n::bar} o]|$o"
puts "T2=[catch {::n::foo} v]|$v|[catch {namespace origin ::n::foo} o]|$o"
namespace eval n {puts "T3=[catch {bar} v]|$v|[catch {namespace origin bar} o]|$o"
puts "T4=[catch {foo} v]|$v|[catch {namespace origin foo} o]|$o"}
