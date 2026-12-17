namespace eval n {}
rename ::format ::n::format
puts "S1=[catch {format %b 5} v]|$v|[catch {namespace origin format} o]|$o"
namespace eval n {puts "S2=[catch {format %b 5} v]|$v|[catch {namespace origin format} o]|$o"}
puts "T3=[catch {::n::format} v]|$v|[catch {namespace origin ::n::format} o]|$o"
