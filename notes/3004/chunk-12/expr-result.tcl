proc evaluated {text} {return [expr {$text}]}
foreach input {1e300 1e400 1e-400 01 09 2.0 NaN abc} {
    set text [format %s $input]
    set directCode [catch {expr {$text}} direct]
    set procedureCode [catch {evaluated $text} procedure]
    puts [list $input $directCode $direct $procedureCode $procedure]
}
