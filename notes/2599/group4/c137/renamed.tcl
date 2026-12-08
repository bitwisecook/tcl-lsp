oo::class create C {
    self method make {} { return self }
}
oo::objdefine C method make {} { return obj }
puts [C make]
puts [C make]
