cd /var/tmp
for t in $(tmsh list ltm auth profile one-line | awk '{print $4}'); do for n in tl228_ar tl228_nosuch tl228_rp; do echo "auth $t rule $n: $(tmsh create ltm auth profile tl228_ap defaults-from $t rule $n 2>&1 | cut -c1-170)"; [ $n = tl228_ar ] && { tmsh list ltm auth profile tl228_ap 2>/dev/null | grep rule; tmsh delete ltm rule tl228_ar 2>&1; }; tmsh delete ltm auth profile tl228_ap 2>/dev/null; done; done
echo "## fps rule pool"
for n in tl228_rp tl228_nosuch tl228_rmon; do r=$(tmsh create security anti-fraud profile tl228_af rules add { server-side-missing-components { action route pool $n } } 2>&1 | head -2 | tr '\n' ' '); [ -z "$r" ] && [ $n = tl228_rp ] && r="ok; del: $(tmsh delete ltm pool tl228_rp 2>&1)"; echo "$n -> ${r:-ok}"; tmsh delete security anti-fraud profile tl228_af 2>/dev/null; done
echo "## bd"; H=0123456789abcdef0123456789abcdef
P(){ f=$1; shift; for n in tl228_rp tl228_nosuch tl228_rmon; do r=$(tmsh create saas bd profile tl228_s "$@" $f $n 2>&1 | head -2 | tr '\n' ' '); [ -z "$r" ] && [ $n = tl228_rp ] && r="ok; del: $(tmsh delete ltm pool tl228_rp 2>&1)"; echo "$f $n -> ${r:-ok}" | cut -c1-240; tmsh delete saas bd profile tl228_s 2>/dev/null; done; }
B="application-id $H tenant-id x1 api-key x1 protected-endpoints add { e1 { host a.example.test endpoint /x post enabled } }"
P shape-protection-pool $B; P proxy-pool $B shape-protection-pool tl228_rp; P mobile-shape-protection-pool $B shape-protection-pool tl228_rp
echo "## avr/pem"; tmsh modify sys provision fps level none 2>&1; sleep 2; tmsh modify sys provision avr level minimum 2>&1; tmsh modify sys provision pem level minimum 2>&1; tmsh list sys provision one-line | grep level; cat /var/prompt/ps1
