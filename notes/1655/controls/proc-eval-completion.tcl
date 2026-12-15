proc prefix {{script {}}} {
    eval $script
    return fallthrough
}
foreach {label script} {
    empty {} ordinary {return value} level0 {return -level 0 value}
    error {error stop} error_code {return -code error stop}
    break {break} continue {continue}
} {
    set status [catch {prefix $script} result]
    puts [list $label $status $result]
}
