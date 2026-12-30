proc reader {tok} {
    upvar #0 $tok state
    set state(code) [gets $state(sock)]
}
proc caller {tok} {
    upvar #0 $tok state
    fileevent $state(sock) readable [list reader $tok]
    vwait ${tok}(state)
    if {$state(code) >= 300} {return error}
}
