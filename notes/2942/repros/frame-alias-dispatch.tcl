proc viaLateAlias {} {
    lateFrame {::set x selected}
}
proc lateCaller {} {
    set x original
    viaLateAlias
    return $x
}
interp alias {} lateFrame {} ::uplevel 1
puts [list late-alias [lateCaller]]
interp alias {} lateFrame {} ::uplevel 0
puts [list same-frame-alias [lateCaller]]

proc viaCommandList {level source} {
    set command [list ::uplevel $level $source]
    eval $command
}
proc listCaller {level} {
    set x original
    viaCommandList $level {::set x selected}
    return $x
}
set x global
puts [list constructed-caller [listCaller 1] $x]
puts [list constructed-same-frame [listCaller 0] $x]
puts [list constructed-global [listCaller #0] $x]

proc viaEvalAlias {source dest} {
    set first 3
    set second 4
    lateEval [list ::upvar 0 $source $dest]
    incr $dest
    return [list $first $second]
}
interp alias {} lateEval {} ::eval
puts [list computed-alias [viaEvalAlias first linked] [viaEvalAlias second linked]]
