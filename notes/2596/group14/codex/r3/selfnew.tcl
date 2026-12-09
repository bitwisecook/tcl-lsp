oo::class create Actual { method greet {} { return a } }
oo::class create Kid {
    self method new {} { return [Actual new] }
    method greet {} { return k }
}
puts [[Kid new] greet]
set k [Kid new]
puts [$k greet]
