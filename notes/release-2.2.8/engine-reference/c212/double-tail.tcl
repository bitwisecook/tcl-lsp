set inputs [list {NaN()} {NaN(foo)} {NaN(0)} {NaN(_1)} \
    1\u00a0 \u00a01 1\u2003 \u20031 1\u000b \u000b1]
set slot 0
foreach text $inputs {
    incr slot
    set fail untouched
    puts [list $slot [string is double -failindex fail $text] $fail]
}
