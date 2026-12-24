# usage: try NAME 'config text' ; verify then commit
cd /var/tmp
try(){ printf '%s\n' "$2" > tl228_r.conf; v=$(tmsh load sys config merge file /var/tmp/tl228_r.conf verify 2>&1 | grep -vE '^(Loading|Validating|  /var|$)' | tr '\n' ' ' | cut -c1-260); c=$(tmsh load sys config merge file /var/tmp/tl228_r.conf 2>&1 | grep -vE '^(Loading|  /var|$)' | tr '\n' ' '| cut -c1-260); echo "== $1 | verify: ${v:-ok} | commit: ${c:-ok}"; }
tmsh create ltm cipher rule tl228_cr cipher ECDHE
tmsh create ltm pool tl228_rp
for f in exclude require; do
try "cipher-group $f good" "ltm cipher group tl228_cg_$f { allow { f5-default { } } $f { tl228_cr { } } }"
try "cipher-group $f missing" "ltm cipher group tl228_cgm_$f { allow { f5-default { } } $f { tl228_nosuch { } } }"
try "cipher-group $f wrong-kind" "ltm cipher group tl228_cgw_$f { allow { f5-default { } } $f { tl228_rp { } } }"
done
tmsh list ltm cipher group | grep -A12 tl228_ | tr -s ' \n' ' '; echo
echo "-- delete rule in use:"; tmsh delete ltm cipher rule tl228_cr 2>&1
for k in module-score virtual-location; do
try "monitor $k good" "ltm monitor $k tl228_m_$k { defaults-from $(echo $k | tr - _) pool tl228_rp }"
try "monitor $k missing" "ltm monitor $k tl228_mm_$k { defaults-from $(echo $k | tr - _) pool tl228_nosuch }"
tmsh list ltm monitor $k 2>&1 | grep -E 'monitor|pool' | tr -s ' \n' ' '; echo
done
echo "-- delete pool in use:"; tmsh delete ltm pool tl228_rp 2>&1
try "classification ce policies" "ltm classification ce { policies { tl228_nosuch } }"
tmsh list ltm classification ce all-properties 2>&1 | head -20
tmsh help ltm classification ce 2>/dev/null | col -b | head -60
echo "-- saas"; tmsh list saas 2>&1 | head -20
