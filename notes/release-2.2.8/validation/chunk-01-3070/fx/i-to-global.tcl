namespace eval n {proc foo {} {return F} ;# D ::n::foo ::foo
}
rename ::n::foo ::foo
puts "T1=[catch {foo} v]|$v|[catch {namespace origin foo} o]|$o"
puts "T2=[catch {::n::foo} v]|$v|[catch {namespace origin ::n::foo} o]|$o"
namespace eval n {puts "T3=[catch {foo} v]|$v|[catch {namespace origin foo} o]|$o"}
