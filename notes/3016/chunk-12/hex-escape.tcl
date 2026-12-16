foreach {label pattern text} [list \
    single {^\x4$} "\u0004" \
    leadingZeros {^\x041$} A \
    letter {^\x04b$} K \
    nulB {^a\x00b$} "a\u0000b" \
    verticalTab {^a\x00b$} "a\u000b" \
    bracket {^[\x041]$} A \
    wide {^\x10041$} A \
    invalid {^\xG$} G \
    limit [format {^\x%s41$} [string repeat 0 253]] A \
    afterLimit [format {^\x%s41$} [string repeat 0 254]] "\u00041"] {
    set code [catch {regexp $pattern $text} result]
    puts [list $label $code $result]
}
puts [list regsub [regsub -all {\x041} "A-x" Z]]
