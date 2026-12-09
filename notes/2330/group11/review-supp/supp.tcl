set s [encoding convertfrom utf-8 [binary format H* f09f9880]]
puts "len [string length $s]"
foreach enc {cp1252 ebcdic iso8859-2 koi8-r ascii iso8859-1 identity} {
    if {[catch {binary scan [encoding convertto $enc $s] H* h} r]} { set h "err $r" }
    puts "$enc $h"
}
set t "a[encoding convertfrom utf-8 [binary format H* f09f9880]]b"
foreach enc {cp1252 ebcdic} {
    binary scan [encoding convertto $enc $t] H* h
    puts "$enc mixed $h"
}
