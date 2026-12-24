cd /var/tmp
H=0123456789abcdef0123456789abcdef
P(){ f=$1; shift; for n in tl228_rp tl228_nosuch tl228_rmon; do r=$(tmsh create saas bd profile tl228_s "$@" $f $n 2>&1 | head -2 | tr '\n' ' '); [ -z "$r" ] && [ $n = tl228_rp ] && r="ok; del: $(tmsh delete ltm pool tl228_rp 2>&1)"; echo "$f $n -> ${r:-ok}" | cut -c1-240; tmsh delete saas bd profile tl228_s 2>/dev/null; done; }
B="application-id $H tenant-id tenant-example-1 api-key $H protected-endpoints add { e1 { host a.example.test endpoint /x post enabled } }"
P shape-protection-pool $B; P proxy-pool $B shape-protection-pool tl228_rp; P mobile-shape-protection-pool $B shape-protection-pool tl228_rp
for n in tl228_ar tl228_nosuch tl228_rp; do echo "child ocsp rule $n: $(tmsh create ltm auth profile tl228_ap defaults-from ssl_ocsp configuration tl228_k rule $n 2>&1)"; tmsh list ltm auth profile tl228_ap 2>/dev/null | grep rule; tmsh delete ltm auth profile tl228_ap 2>/dev/null; done
tmsh list ltm profile analytics all-properties 2>&1 | head -60; cat /var/prompt/ps1; tmsh modify sys provision fps level minimum 2>&1
