proc alone {x} {try {foo $x} finally {bar}}
proc one {x} {try {foo $x} on error {m o} {bar $m} finally {baz}}
proc several {x} {try {foo $x} on error {m} {bar $m} on break {} {qux} finally {baz}}
proc ok {x} {try {foo $x} on ok {m} {bar $m} finally {baz}}
proc falls {x} {try {foo $x} on error {m} - on break {} {bar} finally {baz}}
proc unbound {x} {try {foo $x} on error {} - on break {} {bar} finally {baz}}
proc trapfalls {x} {try {foo $x} trap A {m} - trap B {} {bar} finally {baz}}
proc empty {x} {try {foo $x} on error {} {bar} finally { }}
