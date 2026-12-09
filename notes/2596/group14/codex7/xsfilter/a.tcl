oo::class create Actual { method greet {} { return a } }
oo::class create Swap {
    superclass oo::class
    method swap args { return [Actual new] }
    filter swap
}
oo::class create Meta { superclass Swap }
Meta create Kid {
    method greet {} { return k }
}
