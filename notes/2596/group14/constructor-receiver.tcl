oo::class create Solo {
    method greet {} { return s }
}
puts [[Solo new] greet]
puts [[Solo create x] greet]
