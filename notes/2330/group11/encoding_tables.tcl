# Single-byte encodings from C Tcl's catalogue through `encoding convertfrom`,
# `encoding convertto` and `encoding names` (#2330). Values print as the hex of
# their UTF-8.
proc hex {s} {
    binary scan [encoding convertto utf-8 $s] H* h
    return $h
}
proc bytes {b} {
    binary scan $b H* h
    return $h
}
proc probe {script} {
    if {[catch {uplevel 1 $script} result]} {
        return [list error $result $::errorCode]
    }
    return [list ok $result]
}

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
