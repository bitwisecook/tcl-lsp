# #2330 product replay: single-byte tables through source, a channel and the
# conversions. Run from an empty directory; prints hex of UTF-8 values.
proc hex {s} {
    binary scan [encoding convertto utf-8 $s] H* h
    return $h
}
proc bytes {b} {
    binary scan $b H* h
    return $h
}
proc write {name args} {
    set f [open $name w]
    fconfigure $f -translation binary
    puts -nonewline $f [binary format H* [join $args ""]]
    close $f
}
proc probe {script} {
    if {[catch {uplevel 1 $script} result]} {
        return [list error $result $::errorCode]
    }
    return [list ok $result]
}

write cp1252.tcl 7365742073202280 8ae9220a
puts [probe {source -encoding cp1252 cp1252.tcl; hex $s}]
write undefined.tcl 73657420732022 81 220a
puts [probe {source -encoding cp1252 undefined.tcl; hex $s}]
puts [probe {source -encoding koi8-r cp1252.tcl; hex $s}]
puts [probe {source -encoding nosuch cp1252.tcl}]
set f [open out.txt w]
fconfigure $f -encoding cp1252
puts [fconfigure $f -encoding]
puts -nonewline $f "€é"
close $f
set f [open out.txt r]
fconfigure $f -translation binary
puts [bytes [read $f]]
close $f
puts [probe {hex [encoding convertfrom cp1252 [binary format H* 808ae9]]}]
puts [probe {hex [encoding convertfrom cp1252 [binary format H* 81]]}]
puts [probe {bytes [encoding convertto cp1252 "\u20ac\u0160\u00e9"]}]
puts [probe {bytes [encoding convertto cp1252 "a\u4e2d"]}]
puts [probe {bytes [encoding convertto cp1252 \u0081]}]
puts [probe {hex [encoding convertfrom ebcdic [binary format H* c1c240]]}]
puts [probe {bytes [encoding convertto ebcdic "AB \u4e2d"]}]
puts [probe {bytes [encoding convertto symbol "a\u03b1\u2200"]}]
puts [probe {hex [encoding convertfrom koi8-ru [binary format H* c1]]}]
puts [probe {hex [encoding convertfrom macRoman [binary format H* 80a5]]}]
puts [probe {encoding convertfrom CP1252 a}]
puts [expr {[lsearch -exact [encoding names] cp1252] >= 0}]
puts [expr {[lsearch -exact [encoding names] koi8-t] >= 0}]

if {[info tclversion] >= 9.0} {
    foreach profile {strict replace tcl8} {
        puts [probe {hex [encoding convertfrom -profile $profile cp1252 [binary format H* 6181]]}]
        puts [probe {hex [encoding convertfrom -profile $profile cp1255 [binary format H* 8a]]}]
        puts [probe {bytes [encoding convertto -profile $profile cp1252 "a\u4e2d"]}]
    }
}
