oo::class create C {method work {} {return 0}}
set m work
puts [[C new] $m]
