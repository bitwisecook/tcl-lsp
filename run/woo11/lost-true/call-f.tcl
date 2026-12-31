oo::class create C {method k {} {}}
oo::objdefine C forward f list
puts [[C new] f 1]
