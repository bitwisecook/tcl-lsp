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
        puts reached
    }
}

set axis [YAxis new]
$axis preparePosition 0
