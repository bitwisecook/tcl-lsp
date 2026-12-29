# An expression with a malformed operand: the first fault wins.
foreach e {"1+\[" "\[list {a}b" "\[" "\"a\[b" "\"a" "\$a(" "\[list \"a\"b\] + 1" "1+\[list a" "1 2 \[" "\"\[list {a}b\]\"" "\$a(\[list {a}b\])" "\[list \{a" "\{a" "\${a" "\"\$a(" "1 + \[aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa bbbbbbbbbbbbbbbbb" "aaaaaaaaaaaaaaaaaaaaa + bbbbbbbbbbbbbbbb + \[foo" "1+\[list \"b" "(1+\[" "1 ? \[a : 2" "\"abc\"d + \[" "\[a;b" "1 &&\n\[foo"} {
  set errorInfo {}
  puts "== $e: [catch {expr $e} m] $m | $errorCode | $errorInfo"
  puts "-- [catch {if $e {}} m] $m"
}
