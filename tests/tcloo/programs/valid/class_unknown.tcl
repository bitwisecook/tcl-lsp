oo::class create C {self method unknown {args} {my new}}
puts [catch {C foo bar baz}]
