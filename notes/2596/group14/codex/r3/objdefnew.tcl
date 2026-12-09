oo::class create Actual { method greet {} { return a } }
oo::class create Kid {
    method greet {} { return k }
}
oo::objdefine Kid method new {} { return [Actual new] }
puts [[Kid new] greet]
set k [Kid new]
puts [$k greet]
