oo::class create Actual { method greet {} { return a } }
oo::class create M { method new {} { return [Actual new] } }
oo::class create Kid {
    self mixin M
    method greet {} { return k }
}
