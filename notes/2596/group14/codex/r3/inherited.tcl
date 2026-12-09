oo::class create Actual { method greet {} { return a } }
oo::class create Base {
    self method new {} { return [Actual new] }
    method greet {} { return b }
}
oo::class create Kid {
    superclass Base
    method greet {} { return k }
}
puts [[Kid new] greet]
set k [Kid new]
puts [$k greet]
