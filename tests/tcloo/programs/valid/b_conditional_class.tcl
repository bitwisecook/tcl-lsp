if {[info commands ::X] eq ""} {oo::class create ::X {method a {} {return 1}}}
puts [[X new] a]
