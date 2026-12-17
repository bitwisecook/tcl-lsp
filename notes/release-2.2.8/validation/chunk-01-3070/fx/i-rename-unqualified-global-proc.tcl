proc foo {} {return F} ;# D ::foo ::bar
rename foo bar
puts "T1=[catch {bar} v]|$v|[catch {namespace origin bar} o]|$o"
puts "T2=[catch {foo} v]|$v|[catch {namespace origin foo} o]|$o"
