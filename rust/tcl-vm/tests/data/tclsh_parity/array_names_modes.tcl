# `array names arrayName ?mode? ?pattern?`.
proc row {label script} {
    set status [catch {uplevel #0 $script} result]
    set code {}
    if {$status} {set code $::errorCode} else {set result [lsort $result]}
    puts [list $label $status $result $code]
}
array set a {k 1 kk 2 {[k]} 3 {} 4 -exact 5 {x y} 6}
array set empty {}
set scalar 1
set mode -regexp
foreach {label script} {
    all             {array names a}
    glob-default    {array names a k*}
    exact           {array names a -exact k}
    exact-glob-text {array names a -exact {[k]}}
    exact-empty     {array names a -exact {}}
    exact-missing   {array names a -exact z}
    glob            {array names a -glob k*}
    glob-class      {array names a -glob {[k]}}
    regexp          {array names a -regexp {^k+$}}
    regexp-space    {array names a -regexp { }}
    regexp-empty    {array names a -regexp {}}
    prefix          {array names a -e k}
    dynamic-mode    {array names a $mode ^k}
    mode-as-pattern {array names a -exact}
    bad-mode        {array names a -bad k}
    empty-mode      {array names a {} k}
    pattern-as-mode {array names a k k}
    bad-regexp      {array names a -regexp (}
    bad-regexp-none {array names empty -regexp (}
    missing         {array names nosuch -exact k}
    missing-bad     {array names nosuch -bad k}
    scalar          {array names scalar -glob *}
    scalar-bad      {array names scalar -bad *}
    empty-bad       {array names empty -bad *}
    too-many        {array names a -exact k extra}
} {
    row $label $script
}
proc local {} {
    array set a {k 1 kk 2}
    list [array names a -exact k] [llength [array names a -regexp k]]
}
row local local
proc traced {name element op} {puts [list trace $name $element $op]}
trace add variable a array traced
row traced {array names a -exact k}
row traced-bad {array names a -bad k}
