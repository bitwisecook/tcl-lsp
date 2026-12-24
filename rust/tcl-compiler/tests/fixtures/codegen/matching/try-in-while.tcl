proc in_while {x} {while {$x} {try {foo $x} on error {m} {bar $m} finally {baz}}}
