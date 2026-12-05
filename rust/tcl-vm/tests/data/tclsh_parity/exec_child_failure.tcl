# How each release reports an exec'd child that exits non-zero, is killed by
# a signal, or writes to stderr: the result, and the error code with the
# child's pid masked.
proc show {script} {
    set ::errorCode NONE
    set code [catch {uplevel 1 $script} result]
    regsub {^(CHILD[A-Z]+) [0-9]+} $::errorCode {\1 PID} ec
    puts [string map [list \n { | }] "$code <$result> <$ec>"]
}
show {exec false}
show {exec sh -c {echo out; exit 3}}
show {exec sh -c {echo out; kill -KILL $$}}
show {exec sh -c {echo out; kill -TERM $$}}
show {exec sh -c {kill -USR1 $$}}
show {exec sh -c {echo out; echo err >&2}}
show {exec sh -c {echo out; echo err >&2; exit 2}}
show {exec sh -c {echo err >&2; kill -KILL $$}}
show {exec -keepnewline sh -c {echo out; echo err >&2}}
show {exec -keepnewline sh -c {printf 'a\n\n'}}
show {exec sh -c {printf 'a\n\n'}}
show {exec -- true}
show {exec -bogus true}
show {exec}
