oo::class create Actual { method greet {} { return a } }
oo::class create M { method new {} { return [Actual new] } }
oo::class create Kid {
    self mixin M
    method greet {} { return k }
}
puts [[Kid new] greet]
set k [Kid new]
puts [$k greet]
