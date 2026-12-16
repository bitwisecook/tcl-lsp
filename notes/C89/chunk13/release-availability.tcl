set body no
set final no
set status [catch {try {set body yes} finally {set final yes}} result]
puts [list [info tclversion] $status $result $body $final]
