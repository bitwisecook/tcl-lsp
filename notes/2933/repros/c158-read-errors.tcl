proc row {name script} {
    set ::errorCode NONE
    set code [catch {uplevel 1 $script} value]
    puts [list $name $code $value $::errorCode]
}
set plain [join {0 .5} {}]
row plain-format {format %d $plain}
set number [join {0 .5} {}]
set ignore [expr {$number + 1}]
row held-format {format %d $number}
row held-hex {format %x $number}
row held-sort {lsort -integer [list $number 1]}
row binary {binary format d abc}
set bad abc
row bool {expr {bool($bad)}}
row neg-inf-root {expr {isqrt(-Inf)}}
row pos-inf-root {expr {isqrt(Inf)}}
row min {expr {min($bad,1)}}
row double {expr {double($bad)}}
