proc row {name script} {
    set ::errorCode NONE
    set code [catch $script value]
    puts [list $name $code $value $::errorCode]
}
row decimal {format %g 99999999999999999999}
row hexadecimal {format %g 0x10000000000000000}
row negative {format %g -99999999999999999999}
row leading-zero {format %g 09}
row hexadecimal-float {format %g 0x1p3}
row nan {format %g NaN}
row uppercase {format %08G NaN}
row signed {format %+g -NaN}
row lsort {lsort -real {NaN 1}}
row lsearch {lsearch -exact -real {NaN 1} 1}
row invalid {format %g number}
