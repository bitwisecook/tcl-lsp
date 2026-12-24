# The error code each release sets when an interpreter path names no
# interpreter, and for the current interpreter's own deletion.
proc show {script} {
    set ::errorCode NONE
    set code [catch {uplevel #0 $script} result]
    puts "$code <$result> <$::errorCode>"
}
interp create a
show {interp issafe {a z}}
show {interp issafe z}
show {interp eval {a z} {set x}}
show {interp eval z {set x}}
show {interp slaves {a z}}
show {interp delete {a z}}
show {interp delete z}
show {interp marktrusted z}
show {interp hidden z}
show {interp recursionlimit {a z}}
show {interp invokehidden z list}
show {interp alias z foo {} list}
show {interp alias {} foo z list}
show {interp expose z list}
show {interp hide z list}
show {interp issafe {a "b c"}}
show {interp eval "\{" x}
show {info loaded z}
show {interp delete {}}
