# A line ending or `-eofchar` in a two-byte encoding is a whole character:
# U+010D, U+0A0D and U+1A01 hold the byte of one and are none.
proc codes {text} {
    set codes {}
    foreach char [split $text {}] {
        lappend codes [format %04X [scan $char %c]]
    }
    return $codes
}
set name [file join [pwd] unicode-lines-[clock clicks].txt]
proc write {text} {
    set channel [open $::name w]
    fconfigure $channel -translation binary
    puts -nonewline $channel [encoding convertto unicode $text]
    close $channel
}
proc source_channel {args} {
    set channel [open $::name]
    fconfigure $channel -encoding unicode
    eval [list fconfigure $channel] $args
    return $channel
}
write "a\u010Db\u0A0Dc\r\nd\re\nf"
foreach translation {auto lf cr crlf} {
    set channel [source_channel -translation $translation]
    puts "$translation read [codes [read $channel]]"
    close $channel
    set channel [source_channel -translation $translation]
    while {[gets $channel line] >= 0} {
        puts "$translation gets [codes $line] eof [eof $channel]"
    }
    close $channel
}
set channel [source_channel]
while {![eof $channel]} {
    puts "two [codes [read $channel 2]]"
}
close $channel
write "a\u1A01\u011Ab\nc\u001Ad\n"
set channel [source_channel -eofchar "\u001A"]
puts "end [codes [read $channel]] eof [eof $channel]"
close $channel
set channel [source_channel -eofchar "\u001A"]
while {[gets $channel line] >= 0} {
    puts "end gets [codes $line] eof [eof $channel]"
}
close $channel
file delete $name
