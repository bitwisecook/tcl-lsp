set s "a[encoding convertfrom utf-8 [binary format H* f09f9880]]b"
foreach enc {cp1252 ebcdic ascii iso8859-1} {
    binary scan [encoding convertto -profile tcl8 $enc $s] H* h
    puts "$enc $h"
}
