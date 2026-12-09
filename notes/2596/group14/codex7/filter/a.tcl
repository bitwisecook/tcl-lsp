oo::class create Actual { method greet {} { return a } }
oo::class create Meta {
    superclass oo::class
    method swap args { return [Actual new] }
    filter swap
}
Meta create Kid { method greet {} { return k } }
puts [[Kid new] greet]
