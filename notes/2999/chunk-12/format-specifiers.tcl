foreach spec {{% b} {%b} {%#.30llb} {% d} {%#x}} {
    set code [catch {format $spec 5} result]
    puts [list $spec $code $result]
}
