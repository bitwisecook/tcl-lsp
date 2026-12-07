foreach {file enc} {wide-surrogate.tcl unicode wide-surrogate-after-eof.tcl unicode wide-odd-after-eof.tcl unicode utf8-supplementary.tcl utf-8} {
    set value untouched
    set code [catch {source -encoding $enc $file} result options]
    set errorCode {}
    if {$code} {set errorCode [dict get $options -errorcode]}
    puts [list $file $code [binary encode hex [encoding convertto utf-8 $result]] $errorCode]
}
