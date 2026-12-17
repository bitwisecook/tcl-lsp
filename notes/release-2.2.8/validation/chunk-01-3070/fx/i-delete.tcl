namespace eval n {proc foo {} {return F} ;# D ::n::foo
}
rename ::n::foo {}
puts "T1=[catch {::n::foo} v]|$v|[catch {namespace origin ::n::foo} o]|$o"
namespace eval n {puts "T2=[catch {foo} v]|$v|[catch {namespace origin foo} o]|$o"}
