proc p {x} {try {foo $x} on error {m} {return 1} on break {} {return 2} on continue {} {return 3}}
