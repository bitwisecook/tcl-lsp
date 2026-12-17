proc foo {} {return F} ;# D ::foo ::n::foo
namespace eval n {}
rename ::foo ::n::foo
puts "T1=[catch {foo} v]|$v|[catch {namespace origin foo} o]|$o"
puts "T2=[catch {::n::foo} v]|$v|[catch {namespace origin ::n::foo} o]|$o"
namespace eval n {puts "T3=[catch {foo} v]|$v|[catch {namespace origin foo} o]|$o"}
