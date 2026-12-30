oo::class create C {
    foreach n {red green} {method $n {} [list return $n]}
}
puts [[C new] red]
