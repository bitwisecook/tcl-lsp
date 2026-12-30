# `NaN` as the argument of a math function (#3485).
set x NaN
foreach e {
    abs($x) double($x) int($x) sin($x) max($x,1) min(1,$x) wide($x) entier($x) isqrt($x)
    pow($x,1) fmod($x,2) hypot($x,1) atan2(1,$x) ceil($x) sqrt($x) bool($x) isnan($x)
    isfinite($x)
} {
    set errorCode {}
    puts "$e => [catch {expr $e} m] $m $errorCode"
}
