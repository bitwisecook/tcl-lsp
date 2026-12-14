proc compare {label script} {
    set ::errorCode NONE
    set code [catch $script answer]
    puts [list $label $code $answer $::errorCode]
}
compare fmt-precision-d {format {%.*d} -1 0}
compare fmt-precision-x {format {%.*x} -1 0}
compare sort-hex {lsort -real {0x10 2}}
compare sort-octal {lsort -real {0o17 2}}
compare sort-underscore {lsort -real {1_0 2}}
compare search-hex {lsearch -sorted -real {2 16} 0x10}
compare float-overflow-pos {binary scan [binary format f 1e300] H* hex; set hex}
compare float-overflow-neg {binary scan [binary format f -1e300] H* hex; set hex}
compare float-overflow-edge {binary scan [binary format f 3.5e38] H* hex; set hex}
compare fmt-wide {format %g 99999999999999999999}
compare fmt-wide-hex {format %g 0x10000000000000000}
compare fmt-nan {format %g NaN}
compare reject-subnormal {set number 1e-310; expr {$number*1}}
compare wrap-shift {expr {1 << 64}}
compare wrap-add {set n 9223372036854775807; expr {$n+1}}
compare wrap-neg {set n -9223372036854775808; expr {-$n}}
compare wrap-print {set n 1; expr {$n << 63}}
