oo::class create Base {
    method greet {} { return b }
}
oo::class create Kid {
    superclass Base
    method greet {} { return "kid>[next]" }
}
set k [Kid new]
puts [$k greet]
