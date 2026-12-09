oo::class create Actual { method greet {} { return a } }
oo::class create Kid {
    self method create {name} { return [Actual new] }
    method greet {} { return k }
}
puts [[Kid create x] greet]
puts [[Kid new] greet]
