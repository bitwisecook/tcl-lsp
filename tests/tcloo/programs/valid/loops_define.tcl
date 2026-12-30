oo::class create C
foreach n {red green} {oo::define C method $n {} [list return $n]}
puts [[C new] red]
