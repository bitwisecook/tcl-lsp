proc one {x} {try {foo $x} trap {A B} {m} {bar $m}}
proc mixed {x} {try {foo $x} trap {A B} {m} {bar $m} on error {} {baz} on break {} {qux}}
proc falls {x} {try {foo $x} trap A {m} - trap B {} {bar}}
proc final {x} {try {foo $x} trap {A B} {m} {bar $m} on error {} {qux} finally {baz}}
