# Regular-expression escapes: `\x` takes every hex digit through 8.5 and two from
# 8.6, where `\U` also arrives (#3016).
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
foreach pattern {
    {\u41} {\u0041} {\u00411} {\U0041} {\U00000041} {\U00000041F} {\U0001F600} {\U00110000} {\U10000}
    {\x} {\xg} {\x4} {\x41} {\x041} {\x1F600} {\777} {\400} {\101} {\0} {\08} {(a)\1} {(a)\12} {(a)\0012} {\99} {\9}
    {[\u0041-\u0043]} {[\x41-\x043]} {[\x00041]} {\x10FFFFF} {a\x000000000062} {(?x)\x4 1} {***=\x41} {\x41{2}}
} {
    set row [list $pattern]
    foreach text [list A K a aa aaa abc "a\n" "\u01ff" "\u0100" "\u003f7" "\uf600" "\ufffd" "\u0004" "\u0000" "\u0010FFFF" "\u001f600" "ab" "A1" AA "\u0041F" "@"] {
        if {[catch {regexp -indices $pattern $text m} r]} {set r ERR:$r; lappend row $r; break}
        if {$r} {lappend row $m} else {lappend row -}
    }
    puts $row
}
puts [regexp -about {\x041}]
puts [lsearch -regexp {B A} {^\x041$}]
puts [switch -regexp A {{^\x041$} {set z hit} default {set z miss}}]
proc p {s} {regexp {^\x041$} $s}
puts [p A]
puts [regexp {^\x0004a$} J]
