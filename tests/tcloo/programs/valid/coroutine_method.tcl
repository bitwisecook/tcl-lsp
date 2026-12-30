oo::class create G {method run {} {yield [info coroutine]; yield 1; yield 2}; method start {} {coroutine ::cc my run}}
[G new] start; puts [cc][cc]
