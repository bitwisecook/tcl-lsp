# Where `info frame` places a script that runs in an interpreter (#3008).
if {[info tclversion] < 8.5} {puts none; exit}

interp create c
proc where {label frame} {
    puts "$label [dict get $frame type] [dict get $frame line] [dict exists $frame file]"
}
c alias where where
where literal [c eval {
    info frame 0
}]
where named [interp eval c {

    info frame 0}]
where own [interp eval {} {
    info frame 0}]
where words [c eval info frame 0]
where list [c eval [list info frame 0]]
set script {
    info frame 0}
where variable [c eval $script]
where own-variable [interp eval {} $script]
where continued [c eval \
    $script]
where built [c eval "\n\ninfo frame 0"]
proc forward {script} {
    c eval $script
}
where forwarded [forward {
    info frame 0
}]
where forwarded-variable [forward $script]
c eval {
    proc p {} {
        where procedure [info frame 0]
    }
    p
}
c eval {interp create d}
interp eval {c d} {
    proc q {} {
        info frame 0
    }
}
where grandchild [interp eval {c d} q]
puts [c eval {info frame}]
puts [catch {c eval {
    info frame 0
    error failed
}}]
puts $errorInfo
puts [catch {c eval {
    error} {
    failed} { }}]
puts $errorInfo
