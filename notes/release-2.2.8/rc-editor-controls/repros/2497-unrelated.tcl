oo::class create BaseAxis {
    constructor {} {}

    method preparePosition {bj} {
        my CalculateAxisPosition
    }

}
oo::class create YAxis {
    superclass BaseAxis

    constructor {} {}

    # 0 references
    method CalculateAxisPosition {} {
        # do something...
    }
}

oo::class create Other {
    method CalculateAxisPosition {} {}
    method callOther {} {my CalculateAxisPosition}
}
