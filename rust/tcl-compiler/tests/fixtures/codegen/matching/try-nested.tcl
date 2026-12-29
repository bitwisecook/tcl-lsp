proc nested {x} {try {try {foo $x} on error {m} {bar $m}} finally {baz}}
proc value {x} {set r [try {foo $x} finally {bar}]}
