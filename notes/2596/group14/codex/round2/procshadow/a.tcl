oo::class create Base {
    method greet {} { return b }
}
oo::class create Kid {
    superclass Base
}
