# Where a search that resumes along the subject sees its start: `\A`, `\m`,
# `\y` and their opposites at the resume point, `^` with its own rule.
foreach re {{\Aa} {^a} {(?n)^a} {\ma} {\Ma} {\ya} {\Ya} {a\M} {a(?=a)}} {
    foreach s [list aaa "aa\na a"] {
        puts [list $re $s all [regexp -all -inline -indices $re $s] \
            start [regexp -inline -indices -start 1 $re $s] \
            both [regexp -all -inline -indices -start 1 $re $s] \
            sub [regsub -all $re $s X] [regsub -start 1 $re $s X]]
    }
}
