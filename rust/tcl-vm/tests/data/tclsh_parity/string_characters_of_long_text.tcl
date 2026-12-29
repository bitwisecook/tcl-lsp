fconfigure stdout -encoding utf-8
set s [string repeat a\u4e00\u00e9\0 70]
puts [string length $s]
foreach i {0 1 2 253 254 255 256 279 280 -1 end end-1} {
    puts [list $i [string index $s $i] [string range $s $i 256] [string range $s 250 $i]]
}
set b [binary format H* 00ff80c3a94180]
puts [list [string length $b] [string index $b 1] [string index $b end] [string index $b 7] [string range $b 1 3]]
foreach t [list abc \u4e00x "a b c" {} x] {
    puts [list [string length $t] [string index $t 0] [string index $t 1] [string range $t 1 end] [string range $t 3 1]]
    puts [list [catch {string index $t z} m] $m [catch {string range $t 0 z} m] $m]
}
puts [string index [list a b {c d}] end-1][string length [list a b]]
