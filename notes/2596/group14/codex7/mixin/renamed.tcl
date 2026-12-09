oo::class create Actual { method greet {} { return a } }
oo::class create M { method new {} { return [Actual new] } }
oo::class create Meta { superclass oo::class; mixin M }
Meta create Kid { method hello {} { return k } }
puts [[Kid new] hello]
