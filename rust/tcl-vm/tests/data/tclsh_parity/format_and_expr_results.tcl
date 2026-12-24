# `format` accepts `%b` from 8.6, and `expr` gives a converted operand its own
# spelling (#2999, #3004).
foreach spec {{% b} {%b} {%#.30llb} {% d} {%#x}} {
    set code [catch {format $spec 5} result]
    puts [list $spec $code $result]
}
proc evaluated {text} {return [expr {$text}]}
foreach input {1e300 1e400 1e-400 01 09 2.0 NaN abc} {
    set text [format %s $input]
    set directCode [catch {expr {$text}} direct]
    set procedureCode [catch {evaluated $text} procedure]
    puts [list $input $directCode $direct $procedureCode $procedure]
}
