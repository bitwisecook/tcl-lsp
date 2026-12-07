foreach {file enc} {utf8-bom-crlf-eof.tcl utf-8 odd-utf16.tcl unicode utf16-eof.tcl unicode bad-utf8.tcl utf-8} {
    set value untouched
    set code [catch {source -encoding $enc $file} result options]
    set errorCode {}
    if {$code} {set errorCode [dict get $options -errorcode]}
    puts [list $file $code $result $value $errorCode]
}
