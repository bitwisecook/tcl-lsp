proc one {x} {try {foo $x} on error {m o} {bar $m $o}}
proc several {x} {try {foo $x} on error {m} {return 1} on break {} {return 2} on continue {} {return 3}}
proc falls {x} {try {foo $x} on error {m} - on return {} - on break {} {bar} on 7 {r} {baz $r}}
proc ok {x} {try {foo $x} on ok {r} {bar $r} on error {e} {baz $e}}
proc same {x} {try {foo $x} on error {} {bar} on error {} {baz}}
proc none {x} {try {foo $x}}
proc empty {x} {try {foo $x} on error {} {}}
proc last {x} {try {foo $x} on error {} -}
proc element {x} {try {foo $x} on error {a(1)} {bar}}
