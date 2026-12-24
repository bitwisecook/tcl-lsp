# Channels in two-byte and escape encodings: the shift state a channel keeps
# between writes and reads, how its output ends, and a pair split between two
# buffers (#2997).
set path channel_multibyte-[expr {int(rand()*1e9)}]-[clock clicks].tmp
proc chars s {
    set out {}
    foreach char [split $s {}] {append out [format %x. [scan $char %c]]}
    return $out
}
proc open_as {access encoding {translation lf}} {
    set channel [open $::path $access]
    fconfigure $channel -encoding $encoding -translation $translation
    return $channel
}
proc stored {} {
    set channel [open $::path]
    fconfigure $channel -translation binary
    binary scan [read $channel] H* bytes
    close $channel
    return $bytes
}
foreach encoding {shiftjis euc-jp gb2312 iso2022-jp iso2022} {
    set text \u3042
    set channel [open_as w $encoding]
    puts "$encoding is [fconfigure $channel -encoding]"
    puts $channel A${text}\u3044B
    puts -nonewline $channel $text
    puts $channel \u3044
    puts -nonewline $channel $text
    close $channel
    puts "$encoding file [stored]"

    set channel [open_as r $encoding]
    gets $channel line
    puts "$encoding gets [chars $line]"
    puts "$encoding read 1 [chars [read $channel 1]]"
    puts "$encoding rest [chars [read $channel]] [eof $channel]"
    close $channel

    set channel [open_as r $encoding]
    read $channel 2
    fconfigure $channel -encoding iso8859-1
    puts "$encoding then iso8859-1 [chars [read $channel]]"
    close $channel

    set channel [open_as w $encoding]
    puts -nonewline $channel $text
    fconfigure $channel -encoding iso8859-1
    puts -nonewline $channel \u00e9
    close $channel
    puts "$encoding switched [stored]"

    set channel [open_as w $encoding crlf]
    puts $channel $text
    puts $channel $text
    close $channel
    puts "$encoding crlf [stored]"

    set channel [open_as w $encoding]
    for {set i 0} {$i < 3000} {incr i} {
        puts -nonewline $channel x${text}\u3044
        if {$i % 37 == 0} {puts $channel ""}
    }
    close $channel
    set channel [open_as r $encoding]
    set lines 0
    set characters 0
    while {[gets $channel line] >= 0} {
        incr lines
        incr characters [string length [string map [list x$text\u3044 xyz] $line]]
        incr characters [llength [split $line $text]]
    }
    close $channel
    puts "$encoding long [file size $path] $lines $characters"
}
file delete $path
