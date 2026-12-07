set variables "message {options"
proc run {variables} {
    set ::visited no
    set status [catch {
        try {set ::visited yes; error boom} on error $variables {return $message}
    } result]
    return [list $status $result $::visited]
}
puts [run $variables]
puts [run {message options}]
