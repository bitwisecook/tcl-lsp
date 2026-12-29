# `scan` reads, bounds and stores its fields as each release's C does.
proc try {args} {
    set code [catch $args result]
    puts [list $args $code $result]
}
proc tryvars {string format names} {
    foreach name $names {
        catch {unset $name}
    }
    set code [catch [linsert $names 0 scan $string $format] result]
    set values {}
    foreach name $names {
        if {[info exists $name]} {
            lappend values [set $name]
        } else {
            lappend values (none)
        }
    }
    puts [list $string $format $code $result $values]
}

# One line of the values several formats read from a string, or their messages.
proc trymany {string formats} {
    set row [list $string]
    foreach format $formats {
        catch {scan $string $format} result
        lappend row $result
    }
    puts $row
}

# Integers: prefixes, signs, bounds and size modifiers.
set numbers {
    0 -0 +0 5 -5 +5 007 08 -08 0x1f -0x1f 0X1F 0x 0xg 0b101 0b2 0o17 0d9 1f
    2147483647 2147483648 -2147483648 -2147483649 4294967295 4294967296
    -4294967295 -4294967296 9223372036854775807 9223372036854775808
    -9223372036854775808 -9223372036854775809 18446744073709551615
    18446744073709551616 -18446744073709551615 -18446744073709551616
    207698809136909011942886895 -207698809136909011942886895
    ffffffff 80000000 ffffffffffffffff -ffffffffffffffff 10000000000000000
    37777777777 1777777777777777777777 - + -x x 1_000
}
foreach verb {d i o x u X b} {
    foreach number $numbers {
        trymany $number [list %$verb %h$verb %l$verb %ll$verb %L$verb %q$verb]
    }
}

# A width counts the sign and the prefix.
foreach string {123456 -123456 0x1234 -0x12 0 - + 0x} {
    foreach width {0 1 2 3 4 20} {
        trymany $string [list %${width}d%n %${width}i%n %${width}x%n %${width}o%n %${width}f%n %${width}s%n]
    }
}

# Floating point.
foreach string {
    1 -1 1. .5 -.5 . -. 1e5 1e 1e+ 1e+5x 1.5e-3 1e400 -1e400 1e-400 e5
    Inf -Inf inf infinity Infinity infin infinitx in i nan NaN n -nan nan(12) 0x10 1_0 010 08.5
} {
    trymany $string {%f %e %g %2f %4g %lf %llf}
}

# Positions, places left empty, and the count.
foreach {string format} {
    {abc def ghi} {%2$s %1$s %3$s}
    {abc def ghi} {%3$s}
    {abc def ghi} {%s%s}
    {abc def ghi} {%*s%s%s%s}
    {abc def ghi} {%1$s %*s %2$s}
    {12 x} {%d %d %d}
    {12 x} {%3$d %1$d}
    abc {bogus%c%c%c}
    abc {bogus%1$c%5$c%10$c}
    {} {%d %s}
    {   } {%d %s}
    {} {%n %s}
    {} %%
    % %%
    a %%%d
    %5 %%%d
    {} abc
    abc abd%d
    {} {%2$s}
    { a} %c%c
    é☃x {%1[é]%n%c%n%s}
} {
    try scan $string $format
    tryvars $string $format {a b c}
    tryvars $string $format {a b}
    tryvars $string $format a
}

# Every malformed format, and what it leaves in errorCode.
foreach format {
    {%s%1$s} {%1$s%s} {%1$s%*s%s} {%*s%1$s} {%0$s} {%5$s} {%1$s%1$s}
    %5c %lc %Lc %ls %lls %hs %hc %ln %l\[a] %\[a %\[] %\[^] %\[ % %* %y %5 %1$ %*1$d %jd %zd %td %hhd
    %d%y %5y%s%s%s %99999999999999999999d %9223372036854775807d %E %G %F %a
} {
    foreach names {{} a {a b}} {
        set code [catch [linsert $names 0 scan {12 34} $format] result]
        puts [list $format $names $code $result [expr {$code ? $::errorCode : ""}]]
    }
}

# 8.4 and 8.5 crash on a position this large.
if {$tcl_version >= 8.6} {
    puts [list [catch {scan a {%2147483647$s}} result] $result]
}

# A variable that refuses its value does not stop the ones after it.
array set arr {k v}
array set brr {k v}
puts [list [catch {scan {1 2 3} {%d %d %d} arr x brr} result] $result $x]
puts [list [catch {scan {4 5} {%d %d} arr(n) y} result] $result $arr(n) $y]
