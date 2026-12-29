proc f {x} {if {[info object isa object $x] && [info object isa typeof $x C]} {return [$x m]}; return no}
oo::class create C {method m {} {return m}}
puts [f [C new]][f zz]
