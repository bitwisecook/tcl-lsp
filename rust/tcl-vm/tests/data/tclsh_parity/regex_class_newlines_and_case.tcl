# `\W`, `\D` and `\S` are `[^...]` brackets, so they stop at a newline with
# -line and -linestop; -nocase takes [[:upper:]] and [[:lower:]] as alnum.
set lines "a\nb 1_\tZ\n\n. c"
foreach switches {-- -line -linestop -lineanchor} {
    foreach pattern {
        {\W} {\W+} {\D+} {\S+} {\w+} {\d} {\s+} {[^a]+} {[\w]+} {.+}
        {(?n)\W+} {(?p)\D+} {(?w)\W+} {(?s)\W+} {\ma\W} {\y\W+\y}
        {(?=\W).} {(?!\D).} {\W{2,}}
    } {
        if {![string compare $switches --]} {
            set count [regsub -all -- $pattern $lines X result]
        } else {
            set count [regsub -all $switches -- $pattern $lines X result]
        }
        puts [list $switches $pattern $count $result]
    }
}
foreach switches {-- -nocase} {
    foreach pattern {
        {[[:upper:]]+} {[[:lower:]]+} {[^[:upper:]]+} {[^[:lower:]]+}
        {(?i)[[:upper:]]} {[[:upper:]_]+} {[[:alpha:]]+} {[[:alnum:]]+}
        {[[:digit:]]+} {[[:xdigit:]]+} {[[:punct:]]+} {(?in)[^[:lower:]]+}
        {(?c)[[:upper:]]+}
    } {
        if {![string compare $switches --]} {
            set count [regsub -all -- $pattern $lines X result]
        } else {
            set count [regsub -all $switches -- $pattern $lines X result]
        }
        puts [list $switches $pattern $count $result]
    }
}
