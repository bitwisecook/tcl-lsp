oo::class create Actual { method greet {} { return a } }
oo::class create Meta {
    superclass oo::class
    method new {} { return [Actual new] }
}
Meta create Kid {
    method greet {} { return k }
}
puts [[Kid new] greet]
set k [Kid new]
puts [$k greet]
