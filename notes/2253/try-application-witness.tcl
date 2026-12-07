set variables "message {options"
proc run {variables} {
    try {error boom} on error $variables {return $message}
}
puts [list [catch {run $variables} result] $result]
puts [list [catch {run {message options}} result] $result]
