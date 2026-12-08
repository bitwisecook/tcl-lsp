oo::class create C {
    self method make {} { return self }
}
oo::objdefine C method build {} { return obj }
puts [C make]
puts [C build]
