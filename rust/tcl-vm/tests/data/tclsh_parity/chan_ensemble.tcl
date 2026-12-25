# `chan` runs the channel commands and names itself in their errors.
proc t {s} {
    set code [catch {uplevel #0 $s} r]
    puts [list $s $code $r]
    if {$code} { puts [list $::errorCode] }
}
foreach s {
    chan {chan nosuch x} {chan blocked} {chan close} {chan close a b c}
    {chan eof} {chan configure} {chan names a b} {chan pending}
    {chan pending output stdout} {chan pending inp stdout}
    {chan pending foo stdin} {chan pending output stdin}
    {chan pending input nosuch} {chan truncate} {chan truncate nosuch}
    {chan truncate stdin -1} {chan truncate stdin x} {chan truncate stdin 0}
    {chan puts} {chan gets} {chan read} {chan read stdin 1 2}
    {chan read -nonewline stdin 2} {chan seek} {chan tell} {chan flush}
    {chan tell nosuch} {chan blocked nosuch} {chan blocked stdin}
    {chan eof nosuch} {chan isbinary} {chan isbinary nosuch}
    {chan names std*} {chan names nosuch*} {file channels std*}
    {chan puts -nonewline stdout {}} {chan configure stdin -buffer x y}
    {close stdin foo} {close stdout r} {close stdin w} {close nosuch read}
    {close nosuch a b} {fblocked nosuch} {tell nosuch}
    {read stdin 1 2} {read -nonewline stdin 2} {namespace exists ::tcl::chan}
} { t $s }
if {[info commands chan] != {}} {
    set map [namespace ensemble configure chan -map]
    puts [list [dict get $map gets] [dict get $map eof]]
    puts [namespace which -command ::tcl::chan::gets]
    rename chan channels
    t {channels gets}
    t {channels nosuch}
}
